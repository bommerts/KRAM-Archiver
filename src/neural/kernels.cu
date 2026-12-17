typedef unsigned char  u8;
typedef unsigned short u16;
typedef unsigned int   u32;
typedef unsigned long long u64;

__device__ __forceinline__ float bf16_to_f32(u16 b) {
    return __uint_as_float(((u32)b) << 16);
}
__device__ __forceinline__ u16 f32_to_bf16(float f) {
    u32 u = __float_as_uint(f);
    u += 0x7FFFu + ((u >> 16) & 1u);
    return (u16)(u >> 16);
}

/* Saturate finite results to E4M3. Match Kram's signed zero on NaN. */
__device__ __forceinline__ float fp8_input(float v) {
    u32 bits = __float_as_uint(v);
    return __uint_as_float((bits & 0x7FFFFFFFu) > 0x7F800000u ? (bits & 0x80000000u) : bits);
}
__device__ __forceinline__ u16 pack_fp8(float lo, float hi) {
    u16 pair;
    asm("cvt.rn.satfinite.e4m3x2.f32 %0, %1, %2;" : "=h"(pair) : "f"(fp8_input(hi)), "f"(fp8_input(lo)));
    return pair;
}

/* 1. Token Embedding Lookup: d_x[b, d] = embed[cur_toks[b], d] */
extern "C" __global__ void k_embed_lookup(const u16 *embed, const u32 *cur_toks, u16 *out_x, int B, int H) {
    int b = blockIdx.y;
    int d = blockIdx.x * blockDim.x + threadIdx.x;
    if (b < B && d < H) {
        u32 tid = cur_toks[b];
        out_x[(size_t)b * H + d] = embed[(size_t)tid * H + d];
    }
}

/* 2. RMSNorm (1 block of 256 threads per row b) */
extern "C" __global__ void k_rmsnorm(const u16 *x, const u16 *w, u16 *out, int B, int H, float eps) {
    int b = blockIdx.x;
    if (b >= B) return;
    const u16 *xr = x + (size_t)b * H;
    u16 *orow = out + (size_t)b * H;
    float sum = 0.0f;
    for (int i = threadIdx.x; i < H; i += blockDim.x) {
        float v = bf16_to_f32(xr[i]);
        sum += v * v;
    }
    __shared__ float s_sum[256];
    s_sum[threadIdx.x] = sum;
    __syncthreads();
    for (int s = 128; s > 0; s >>= 1) {
        if (threadIdx.x < s) s_sum[threadIdx.x] += s_sum[threadIdx.x + s];
        __syncthreads();
    }
    float inv = rsqrtf(s_sum[0] / (float)H + eps);
    for (int i = threadIdx.x; i < H; i += blockDim.x) {
        float v = bf16_to_f32(xr[i]) * inv * bf16_to_f32(w[i]);
        orow[i] = f32_to_bf16(v);
    }
}

/* 3. Fused Residual Add + RMSNorm */
extern "C" __global__ void k_residual_rmsnorm(u16 *x, const u16 *delta, const u16 *w, u16 *out, int B, int H, float eps) {
    int b = blockIdx.x;
    if (b >= B) return;
    u16 *xr = x + (size_t)b * H;
    const u16 *dr = delta + (size_t)b * H;
    u16 *orow = out + (size_t)b * H;
    float sum = 0.0f;
    for (int i = threadIdx.x; i < H; i += blockDim.x) {
        float v = bf16_to_f32(xr[i]) + bf16_to_f32(dr[i]);
        u16 vb = f32_to_bf16(v);
        xr[i] = vb;
        float vf = bf16_to_f32(vb);
        sum += vf * vf;
    }
    __shared__ float s_sum[256];
    s_sum[threadIdx.x] = sum;
    __syncthreads();
    for (int s = 128; s > 0; s >>= 1) {
        if (threadIdx.x < s) s_sum[threadIdx.x] += s_sum[threadIdx.x + s];
        __syncthreads();
    }
    float inv = rsqrtf(s_sum[0] / (float)H + eps);
    for (int i = threadIdx.x; i < H; i += blockDim.x) {
        float v = bf16_to_f32(xr[i]) * inv * bf16_to_f32(w[i]);
        orow[i] = f32_to_bf16(v);
    }
}

/* 5. SwiGLU on fused [Gate | Up] matrix [B, 2*I] -> [B, I] */
extern "C" __global__ void k_swiglu(const u16 *gu, u16 *out, int B, int I) {
    int b = blockIdx.y;
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    if (b < B && i < I) {
        const u16 *row = gu + (size_t)b * (size_t)(2 * I);
        float g = bf16_to_f32(row[i]);
        float u = bf16_to_f32(row[I + i]);
        float sg = g / (1.0f + expf(-g));
        out[(size_t)b * I + i] = f32_to_bf16(sg * u);
    }
}

/* 6. Dynamic Per-Tensor AbsMax + BF16 -> FP8 E4M3 Quantization */
extern "C" __global__ void k_absmax_init(u32 *d_max_u32) { if (threadIdx.x == 0) *d_max_u32 = 0; }
extern "C" __global__ void k_bf16_absmax(const u16 *x, int N, u32 *d_max_u32) {
    float lm = 0.0f;
    int tid = blockIdx.x * blockDim.x + threadIdx.x;
    int stride = gridDim.x * blockDim.x;
    for (int i = tid; i < N; i += stride) {
        float v = fabsf(bf16_to_f32(x[i]));
        if (v > lm) lm = v;
    }
    /* The maximum of finite, nonnegative floats can use integer warp
     * reductions. The comparison above also preserves NaN handling. */
    __shared__ u32 peaks[8];
    u32 warp_max = __reduce_max_sync(0xffffffffu, __float_as_uint(lm));
    if (!(threadIdx.x & 31)) peaks[threadIdx.x >> 5] = warp_max;
    __syncthreads();
    if (threadIdx.x < 32) {
        u32 value = (threadIdx.x < 8) ? peaks[threadIdx.x] : 0;
        u32 block_max = __reduce_max_sync(0xffffffffu, value);
        if (threadIdx.x == 0) atomicMax(d_max_u32, block_max);
    }
}
extern "C" __global__ void k_bf16_to_fp8(const u16 *x, u8 *out_fp8, int N, const u32 *d_max_u32, float *d_scale_out) {
    float amax = __uint_as_float(*d_max_u32);
    float scale = (amax > 1e-6f) ? (amax / 448.0f) : 1.0f;
    float inv_scale = 1.0f / scale;
    int tid = blockIdx.x * blockDim.x + threadIdx.x;
    if (tid == 0) *d_scale_out = scale;
    int stride = gridDim.x * blockDim.x;
    // Device allocations are naturally aligned. A thread handles one
    // adjacent pair, with a bounded scalar tail for an odd element count.
    const u32 *input = (const u32 *)x;
    u16 *output = (u16 *)out_fp8;
    for (int i = tid; i < N / 2; i += stride) {
        u32 pair = input[i];
        output[i] = pack_fp8(bf16_to_f32((u16)pair) * inv_scale,
                             bf16_to_f32((u16)(pair >> 16)) * inv_scale);
    }
    if ((N & 1) && tid == 0)
        out_fp8[N - 1] = (u8)pack_fp8(bf16_to_f32(x[N - 1]) * inv_scale, 0.0f);
}

/* 7. QKV Bias + RoPE + KV Cache Write (reads dynamic step pos from d_pos[0]) */
extern "C" __global__ void k_rope_kv_write(
    const u16 *qkv, const u16 *qkv_bias,
    const float *cos_tbl, const float *sin_tbl,
    u16 *q_out, u16 *k_cache, u16 *v_cache,
    const int *d_pos, int B, int Hq, int Hkv, int Dh, int max_seq)
{
    int pos = d_pos[0];
    int b = blockIdx.y;
    int h = blockIdx.x;
    int half = Dh >> 1;
    int d = threadIdx.x;
    if (b >= B || d >= half) return;
    int qdim = Hq * Dh;
    int kvdim = Hkv * Dh;
    int qkv_stride = qdim + 2 * kvdim;
    const u16 *row = qkv + (size_t)b * qkv_stride;
    float c = cos_tbl[pos * half + d];
    float s = sin_tbl[pos * half + d];
    if (h < Hq) {
        int off = h * Dh;
        float x0 = bf16_to_f32(row[off + d])        + bf16_to_f32(qkv_bias[off + d]);
        float x1 = bf16_to_f32(row[off + half + d]) + bf16_to_f32(qkv_bias[off + half + d]);
        q_out[(size_t)b * qdim + off + d]        = f32_to_bf16(x0 * c - x1 * s);
        q_out[(size_t)b * qdim + off + half + d] = f32_to_bf16(x1 * c + x0 * s);
    } else {
        int kh = h - Hq;
        if (kh >= Hkv) return;
        int koff = qdim + kh * Dh;
        int voff = qdim + kvdim + kh * Dh;
        float k0 = bf16_to_f32(row[koff + d])        + bf16_to_f32(qkv_bias[koff + d]);
        float k1 = bf16_to_f32(row[koff + half + d]) + bf16_to_f32(qkv_bias[koff + half + d]);
        float v0 = bf16_to_f32(row[voff + d])        + bf16_to_f32(qkv_bias[voff + d]);
        float v1 = bf16_to_f32(row[voff + half + d]) + bf16_to_f32(qkv_bias[voff + half + d]);
        size_t kv_base = (((size_t)b * Hkv + kh) * max_seq + pos) * Dh;
        k_cache[kv_base + d]        = f32_to_bf16(k0 * c - k1 * s);
        k_cache[kv_base + half + d] = f32_to_bf16(k1 * c + k0 * s);
        v_cache[kv_base + d]        = f32_to_bf16(v0);
        v_cache[kv_base + half + d] = f32_to_bf16(v1);
    }
}

/* 8. Tiled Warp-Shared Online Flash-GQA Attention!
 * 1 block per (b, kv_h), blockDim = (32, gqa_ratio, 1). All gqa_ratio warps
 * cooperatively load TILE=16 KV vectors into shared mem (7-8x less VRAM BW!)
 * and reduce Q.K purely in warp registers via __shfl_xor_sync! */
__device__ __forceinline__ void attention(
    const u16 *q, const u16 *k_cache, const u16 *v_cache,
    u16 *out, const int *d_pos, int B, int Hq, int Hkv, int Dh, int max_seq, float scale)
{
    int pos = d_pos[0];
    int b = blockIdx.y;
    int kvh = blockIdx.x;
    int lane = threadIdx.x;
    int w = threadIdx.y;
    int gqa = blockDim.y;
    if (b >= B || kvh >= Hkv) return;
    int qh = kvh * gqa + w;
    const int epl = Dh >> 5;
    float qv[4];
    float acc[4] = { 0.0f, 0.0f, 0.0f, 0.0f };
    const u16 *qptr = q + ((size_t)b * Hq + qh) * Dh;
    /* Constant bounds keep Q and the running result in registers. Preserve
     * the order of the dot products and online softmax for older streams. */
    #pragma unroll
    for (int j = 0; j < 4; j++) if (j < epl) qv[j] = bf16_to_f32(qptr[lane + (j << 5)]) * scale;
    const u16 *kb = k_cache + ((size_t)b * Hkv + kvh) * max_seq * Dh;
    const u16 *vb = v_cache + ((size_t)b * Hkv + kvh) * max_seq * Dh;
    __shared__ __align__(16) u16 s_K[8 * 128];
    __shared__ __align__(16) u16 s_V[8 * 128];
    int flat_tid = w * 32 + lane;
    int nthreads = gqa * 32;
    float m = -1e30f;
    float l = 0.0f;
    int total_t = pos + 1;
    for (int t0 = 0; t0 < total_t; t0 += 8) {
        int tlen = total_t - t0;
        if (tlen > 8) tlen = 8;
        int copy_elems = tlen * Dh;
        const u16 *kt = kb + (size_t)t0 * Dh;
        const u16 *vt = vb + (size_t)t0 * Dh;
        for (int idx = flat_tid; idx < copy_elems / (sizeof(uint4)/2); idx += nthreads) {
            ((uint4 *)s_K)[idx] = ((const uint4 *)kt)[idx];
            ((uint4 *)s_V)[idx] = ((const uint4 *)vt)[idx];
        }
        __syncthreads();
        /* Each butterfly keeps one time in each half of a lane pair.
         * Pack three time bits while preserving the original per-lane
         * products and the 16, 8, 4, 2, 1 reduction order. */
        float dots[8];
        #pragma unroll
        for (int tt = 0; tt < 8; ++tt) {
            const u16 *kr = s_K + tt * Dh;
            float dot = 0.0f;
            if (tt < tlen) {
                #pragma unroll
                for (int j = 0; j < epl; ++j)
                    dot += qv[j] * bf16_to_f32(kr[lane + (j << 5)]);
            }
            dots[tt] = dot;
        }
        #pragma unroll
        for (int s = 16; s > 0; s >>= 1) {
            int active = (8 * s) / 32;
            if (active > 0) {
                #pragma unroll
                for (int j = 0; j < active; ++j) {
                    float a = dots[2*j], c = dots[2*j+1];
                    float local = (lane & s) ? c : a;
                    float peer = (lane & s) ? a : c;
                    dots[j] = local + __shfl_xor_sync(0xffffffffu, peer, s);
                }
            } else {
                dots[0] += __shfl_xor_sync(0xffffffffu, dots[0], s);
            }
        }
        #pragma unroll
        for (int tt = 0; tt < 8; ++tt) {
            if (tt >= tlen) break;
            /* Times occupy bit-reversed lanes. Update the softmax in order. */
            float dot = __shfl_sync(0xffffffffu, dots[0], __brev((u32)tt) >> 27);
            const u16 *vr = s_V + tt * Dh;
            float m_new = (dot > m) ? dot : m;
            float alpha = expf(m - m_new);
            float wt = expf(dot - m_new);
            l = l * alpha + wt;
            #pragma unroll
            for (int j = 0; j < 4; j++) if (j < epl) acc[j] = acc[j] * alpha + wt * bf16_to_f32(vr[lane + (j << 5)]);
            m = m_new;
        }
        __syncthreads();
    }
    u16 *optr = out + ((size_t)b * Hq + qh) * Dh;
    float inv_l = 1.0f / l;
    #pragma unroll
    for (int j = 0; j < 4; j++) if (j < epl) optr[lane + (j << 5)] = f32_to_bf16(acc[j] * inv_l);
}

extern "C" __global__ void k_gqa_flash_decode(
    const u16 *q, const u16 *k_cache, const u16 *v_cache,
    u16 *out, const int *d_pos, int B, int Hq, int Hkv, int Dh, int max_seq, float scale)
{
    /* Constant head dimensions let the compiler remove the per-value
     * tests on the common models. Keep the generic 32/96 element case. */
    if (Dh == 64)
        attention(q, k_cache, v_cache, out, d_pos, B, Hq, Hkv, 64, max_seq, scale);
    else if (Dh == 128)
        attention(q, k_cache, v_cache, out, d_pos, B, Hq, Hkv, 128, max_seq, scale);
    else
        attention(q, k_cache, v_cache, out, d_pos, B, Hq, Hkv, Dh, max_seq, scale);
}

/* 9. Deterministic Top-512 CDF Quantizer + Fused Encode OR Zero-Sync On-GPU rANS Decode!
 * mode=0 (WARMUP): advance cur_toks from d_all_toks[step+1], no output.
 * mode=1 (ENCODE): lookup target token in sorted Top-K CDF, emit (cum,freq) + esc, advance cur_toks.
 * mode=2 (DECODE): run 64-bit rANS decode step ON GPU directly in shared mem, advance cur_toks! */
extern "C" __global__ void k_topk_cdf_and_step(
    const u16 *logits, int B, int V, int top_k,
    int mode, int *d_step, int *d_pos,
    u32 *d_cur_toks,
    const u32 *d_target_all, /* [total_steps * B] for WARMUP/ENCODE */
    u32 *d_out_cf,           /* [L * B] packed (freq<<16)|cum for ENCODE */
    int *d_out_esc,          /* [L * B] -1 or token_id for ENCODE */
    u64 *d_rans_state,       /* [B] 64-bit rANS states for DECODE */
    const u8 *d_rans_bytes,  /* packed rANS streams for DECODE */
    u32 *d_rans_pos,         /* [B] cursors, [B] ends, step count */
    const u32 *d_esc_toks,   /* packed escape token IDs for DECODE */
    u32 *d_esc_pos,          /* [B] cursors, [B] ends */
    u32 *d_decoded_all)      /* [L * B] output decoded tokens for DECODE */
{
    int b = blockIdx.x;
    int tid = threadIdx.x;
    int step = d_step[0];
    if (b >= B) return;

    if (mode == 0) { /* WARMUP: just advance token */
        if (tid == 0) {
            d_cur_toks[b] = d_target_all[(size_t)step * B + b];
        }
        return;
    }

    const u16 *row = logits + (size_t)b * V;
    const uint4 *row8 = (const uint4 *)row;
    int V8 = V >> 3;

    /* Pass 1a: vectorized 128-bit max logit */
    float tmax = -1e30f;
    for (int i = tid; i < V8; i += 256) {
        uint4 v4 = row8[i];
        u16 vals[8];
        vals[0] = (u16)(v4.x & 0xFFFFu); vals[1] = (u16)(v4.x >> 16);
        vals[2] = (u16)(v4.y & 0xFFFFu); vals[3] = (u16)(v4.y >> 16);
        vals[4] = (u16)(v4.z & 0xFFFFu); vals[5] = (u16)(v4.z >> 16);
        vals[6] = (u16)(v4.w & 0xFFFFu); vals[7] = (u16)(v4.w >> 16);
        #pragma unroll
        for (int k = 0; k < 8; k++) {
            float fv = bf16_to_f32(vals[k]);
            if (fv > tmax) tmax = fv;
        }
    }
    __shared__ float s_red[256];
    s_red[tid] = tmax;
    __syncthreads();
    for (int s = 128; s > 0; s >>= 1) {
        if (tid < s && s_red[tid + s] > s_red[tid]) s_red[tid] = s_red[tid + s];
        __syncthreads();
    }
    float row_max = s_red[0];
    __syncthreads();

    /* Pass 1b: vectorized sum_exp + optimistic first-pass candidate gather (delta=9.2f)! */
    __shared__ float s_val[512];
    __shared__ u32   s_id[512];
    __shared__ u32   s_cnt;
    if (tid == 0) s_cnt = 0;
    __syncthreads();
    float lsum = 0.0f;
    float thresh0 = row_max - 9.2f;
    for (int i = tid; i < V8; i += 256) {
        uint4 v4 = row8[i];
        u16 vals[8];
        vals[0] = (u16)(v4.x & 0xFFFFu); vals[1] = (u16)(v4.x >> 16);
        vals[2] = (u16)(v4.y & 0xFFFFu); vals[3] = (u16)(v4.y >> 16);
        vals[4] = (u16)(v4.z & 0xFFFFu); vals[5] = (u16)(v4.z >> 16);
        vals[6] = (u16)(v4.w & 0xFFFFu); vals[7] = (u16)(v4.w >> 16);
        int base_idx = i << 3;
        #pragma unroll
        for (int k = 0; k < 8; k++) {
            float fv = bf16_to_f32(vals[k]);
            lsum += expf(fv - row_max);
            if (fv >= thresh0) {
                u32 idx = atomicAdd(&s_cnt, 1u);
                if (idx < 512u) { s_val[idx] = fv; s_id[idx] = (u32)(base_idx + k); }
            }
        }
    }
    s_red[tid] = lsum;
    __syncthreads();
    for (int s = 128; s > 0; s >>= 1) {
        if (tid < s) s_red[tid] += s_red[tid + s];
        __syncthreads();
    }
    float inv_sum = 1.0f / s_red[0];
    u32 cnt = s_cnt;
    __syncthreads();

    /* Rare fallback if >512 tokens exceeded row_max - 9.2f */
    const float deltas[8] = { 7.6f, 6.4f, 5.4f, 4.4f, 3.4f, 2.2f, 1.0f, 0.0f };
    for (int di = 0; di < 8 && cnt > 512u; di++) {
        if (tid == 0) s_cnt = 0;
        __syncthreads();
        float thresh = row_max - deltas[di];
        for (int i = tid; i < V8; i += 256) {
            uint4 v4 = row8[i];
            u16 vals[8];
            vals[0] = (u16)(v4.x & 0xFFFFu); vals[1] = (u16)(v4.x >> 16);
            vals[2] = (u16)(v4.y & 0xFFFFu); vals[3] = (u16)(v4.y >> 16);
            vals[4] = (u16)(v4.z & 0xFFFFu); vals[5] = (u16)(v4.z >> 16);
            vals[6] = (u16)(v4.w & 0xFFFFu); vals[7] = (u16)(v4.w >> 16);
            int base_idx = i << 3;
            #pragma unroll
            for (int k = 0; k < 8; k++) {
                float fv = bf16_to_f32(vals[k]);
                if (fv >= thresh) {
                    u32 idx = atomicAdd(&s_cnt, 1u);
                    if (idx < 512u) { s_val[idx] = fv; s_id[idx] = (u32)(base_idx + k); }
                }
            }
        }
        __syncthreads();
        cnt = s_cnt;
        __syncthreads(); /* CRITICAL: all warps MUST read s_cnt before tid==0 zeroes it on next iter! */
    }
    if (cnt > 512u) cnt = 0;

    /* Pad to 512 with sentinels & Bitonic sort descending by (val, -id) */
    for (u32 i = tid; i < 512u; i += 256u) {
        if (i >= cnt) { s_val[i] = -1e30f; s_id[i] = 0xFFFFFFFFu; }
    }
    __syncthreads();
    for (u32 k = 2u; k <= 512u; k <<= 1) {
        for (u32 j = k >> 1; j > 0u; j >>= 1) {
            for (u32 i = tid; i < 512u; i += 256u) {
                u32 ixj = i ^ j;
                if (ixj > i) {
                    bool asc = ((i & k) != 0u);
                    float va = s_val[i], vb = s_val[ixj];
                    u32   ia = s_id[i],  ib = s_id[ixj];
                    /* We want descending val, ascending id */
                    bool a_less_b = (va < vb) || (va == vb && ia > ib);
                    bool swap = asc ? (!a_less_b) : a_less_b;
                    if (swap) { s_val[i] = vb; s_val[ixj] = va; s_id[i] = ib; s_id[ixj] = ia; }
                }
            }
            __syncthreads();
        }
    }

    /* Build exact 16-bit CDF (sum == 65536) in thread 0 (K <= 512 takes ~1 us!) */
    __shared__ u32 s_cum[514];
    __shared__ u32 s_frq[513];
    if (tid == 0) {
        int K = (int)cnt;
        if (K > top_k) K = top_k;
        u32 sum_f = 0;
        float prob_sum = 0.0f;
        for (int i = 0; i < K; i++) {
            float p = expf(s_val[i] - row_max) * inv_sum;
            prob_sum += p;
            u32 f = (u32)(p * 65536.0f + 0.5f);
            if (f < 1u) f = 1u;
            if (f > 65000u) f = 65000u;
            s_frq[i] = f;
            sum_f += f;
        }
        float esc_p = 1.0f - prob_sum;
        if (esc_p < 0.0f) esc_p = 0.0f;
        u32 esc_f = (u32)(esc_p * 65536.0f + 0.5f);
        if (esc_f < 1u) esc_f = 1u;
        if (K == 0) { esc_f = 65536u; sum_f = 65536u; }
        else {
            sum_f += esc_f;
            /* Adjust s_frq[0] (or trim smallest tail) so sum_f == 65536 exactly */
            if (sum_f < 65536u) { s_frq[0] += (65536u - sum_f); }
            else {
                u32 excess = sum_f - 65536u;
                if (s_frq[0] > excess + 1u) { s_frq[0] -= excess; }
                else {
                    for (int i = 0; i < K && excess > 0u; i++) {
                        u32 take = (s_frq[i] > 1u) ? (s_frq[i] - 1u) : 0u;
                        if (take > excess) take = excess;
                        s_frq[i] -= take; excess -= take;
                    }
                    if (excess > 0u && esc_f > 1u) {
                        u32 take = esc_f - 1u;
                        if (take > excess) take = excess;
                        esc_f -= take; excess -= take;
                    }
                }
            }
        }
        s_frq[K] = esc_f;
        u32 acc = 0;
        for (int i = 0; i <= K; i++) { s_cum[i] = acc; acc += s_frq[i]; }
        s_cum[K + 1] = 65536u;

        if (mode == 1) { /* ENCODE */
            u32 target = d_target_all[(size_t)step * B + b];
            int hit = K;
            for (int i = 0; i < K; i++) { if (s_id[i] == target) { hit = i; break; } }
            size_t oidx = (size_t)step * B + b;
            d_out_cf[oidx]  = ((s_frq[hit] - 1u) << 16) | (s_cum[hit] & 0xFFFFu);
            d_out_esc[oidx] = (hit < K) ? -1 : (int)target;
            d_cur_toks[b]   = target;
        } else { /* mode == 2: ZERO-SYNC ON-GPU 64-BIT rANS DECODE! */
            u64 st = d_rans_state[b];
            u32 slot = (u32)(st & 0xFFFFu);
            /* Binary search s_cum[0..K+1] */
            int lo = 0, hi = K;
            while (lo < hi) {
                int mid = (lo + hi + 1) >> 1;
                if (s_cum[mid] <= slot) lo = mid; else hi = mid - 1;
            }
            int r = lo;
            st = (u64)s_frq[r] * (st >> 16) + (u64)(slot - s_cum[r]);
            // Each lane owns only its declared bytes and escapes. Leave
            // a bad ID for the host, and keep the next embedding in range.
            u32 rpos = d_rans_pos[b], rend = d_rans_pos[b+B];
            u32 epos = d_esc_pos[b], eend = d_esc_pos[b+B];
            while (st < (1ULL << 31) && st != 0 && rpos < rend) {
                st = (st << 8) | (u64)d_rans_bytes[rpos++];
            }
            u32 token = (r < K) ? s_id[r] : (epos < eend ? d_esc_toks[epos++] : ~0u);
            bool ok = st >= (1ULL << 31) && token < (u32)V;
            if ((u32)(step + 1) == d_rans_pos[2*B]) {
                ok = ok && rpos == rend && epos == eend && st == (1ULL << 31);
            }
            d_rans_state[b] = st;
            d_rans_pos[b] = rpos;
            d_esc_pos[b] = epos;
            d_cur_toks[b] = ok ? token : 0u;
            d_decoded_all[(size_t)step * B + b] = ok ? token : ~0u;
        }
    }
}

/* 10. Barrier-safe step/pos increment (runs AFTER all B blocks of k_topk_cdf_and_step finish!) */
extern "C" __global__ void k_inc_step_pos(int *d_step, int *d_pos) {
    if (threadIdx.x == 0) { d_step[0] += 1; d_pos[0] += 1; }
}
