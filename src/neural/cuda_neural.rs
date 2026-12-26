use crate::*;
use alloc::{vec, vec::Vec};
const WARM_PREFIX: i32 = 32;

type LaunchKernel = unsafe extern "C" fn(
    *mut c_void,
    u32,
    u32,
    u32,
    u32,
    u32,
    u32,
    u32,
    *mut c_void,
    *mut *mut c_void,
    *mut *mut c_void,
) -> i32;
type MatrixMultiply = unsafe extern "C" fn(
    *mut c_void,
    *mut c_void,
    *mut c_void,
    *mut c_void,
    *mut c_void,
    *mut c_void,
    *mut c_void,
    *mut c_void,
    *mut c_void,
    *mut c_void,
    *mut c_void,
    *mut c_void,
    *mut cublasLtMatmulAlgo,
    *mut c_void,
    usize,
    *mut c_void,
) -> i32;

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct cublasLtMatmulAlgo {
    pub(crate) data: [u64; 8],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct cublasLtMatmulHeuristicResult {
    pub(crate) algo: cublasLtMatmulAlgo,
    pub(crate) workspaceSize: usize,
    pub(crate) state: i32,
    pub(crate) wavesCount: f32,
    pub(crate) reserved: [i32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct CudaApi {
    pub(crate) probed: bool,
    pub(crate) ok: bool,
    pub(crate) h_cuda: *mut HINSTANCE__,
    pub(crate) h_nvrtc: *mut HINSTANCE__,
    pub(crate) h_cublasLt: *mut HINSTANCE__,
    pub(crate) cuInit: Option<unsafe extern "C" fn(u32) -> i32>,
    pub(crate) cuDeviceGet: Option<unsafe extern "C" fn(*mut i32, i32) -> i32>,
    pub(crate) cuCtxCreate: Option<unsafe extern "C" fn(*mut *mut c_void, u32, i32) -> i32>,
    pub(crate) cuCtxDestroy: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    pub(crate) cuCtxSetCurrent: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    pub(crate) cuMemAlloc: Option<unsafe extern "C" fn(*mut u64, usize) -> i32>,
    pub(crate) cuMemFree: Option<unsafe extern "C" fn(u64) -> i32>,
    pub(crate) cuMemsetD8: Option<unsafe extern "C" fn(u64, u8, usize) -> i32>,
    pub(crate) cuMemcpyHtoD: Option<unsafe extern "C" fn(u64, *mut c_void, usize) -> i32>,
    pub(crate) cuMemcpyDtoH: Option<unsafe extern "C" fn(*mut c_void, u64, usize) -> i32>,
    pub(crate) cuStreamCreate: Option<unsafe extern "C" fn(*mut *mut c_void, u32) -> i32>,
    pub(crate) cuStreamDestroy: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    pub(crate) cuStreamSynchronize: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    pub(crate) cuModuleLoadData: Option<unsafe extern "C" fn(*mut *mut c_void, *mut c_void) -> i32>,
    pub(crate) cuModuleUnload: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    pub(crate) cuModuleGetFunction:
        Option<unsafe extern "C" fn(*mut *mut c_void, *mut c_void, *mut i8) -> i32>,
    pub(crate) cuLaunchKernel: Option<LaunchKernel>,
    pub(crate) cuStreamBeginCapture: Option<unsafe extern "C" fn(*mut c_void, i32) -> i32>,
    pub(crate) cuStreamEndCapture:
        Option<unsafe extern "C" fn(*mut c_void, *mut *mut c_void) -> i32>,
    pub(crate) cuGraphInstantiateWithFlags:
        Option<unsafe extern "C" fn(*mut *mut c_void, *mut c_void, u64) -> i32>,
    pub(crate) cuGraphLaunch: Option<unsafe extern "C" fn(*mut c_void, *mut c_void) -> i32>,
    pub(crate) cuGraphDestroy: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    pub(crate) cuGraphExecDestroy: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    pub(crate) nvrtcCreateProgram: Option<
        unsafe extern "C" fn(
            *mut *mut c_void,
            *mut i8,
            *mut i8,
            i32,
            *mut *mut i8,
            *mut *mut i8,
        ) -> i32,
    >,
    pub(crate) nvrtcCompileProgram:
        Option<unsafe extern "C" fn(*mut c_void, i32, *mut *mut i8) -> i32>,
    pub(crate) nvrtcGetPTXSize: Option<unsafe extern "C" fn(*mut c_void, *mut usize) -> i32>,
    pub(crate) nvrtcGetPTX: Option<unsafe extern "C" fn(*mut c_void, *mut i8) -> i32>,
    pub(crate) nvrtcGetProgramLogSize: Option<unsafe extern "C" fn(*mut c_void, *mut usize) -> i32>,
    pub(crate) nvrtcGetProgramLog: Option<unsafe extern "C" fn(*mut c_void, *mut i8) -> i32>,
    pub(crate) nvrtcDestroyProgram: Option<unsafe extern "C" fn(*mut *mut c_void) -> i32>,
    pub(crate) cublasLtCreate: Option<unsafe extern "C" fn(*mut *mut c_void) -> i32>,
    pub(crate) cublasLtDestroy: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    pub(crate) cublasLtMatmulDescCreate:
        Option<unsafe extern "C" fn(*mut *mut c_void, i32, i32) -> i32>,
    pub(crate) cublasLtMatmulDescDestroy: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    pub(crate) cublasLtMatmulDescSetAttribute:
        Option<unsafe extern "C" fn(*mut c_void, i32, *mut c_void, usize) -> i32>,
    pub(crate) cublasLtMatrixLayoutCreate:
        Option<unsafe extern "C" fn(*mut *mut c_void, i32, u64, u64, i64) -> i32>,
    pub(crate) cublasLtMatrixLayoutDestroy: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    pub(crate) cublasLtMatmulPreferenceCreate:
        Option<unsafe extern "C" fn(*mut *mut c_void) -> i32>,
    pub(crate) cublasLtMatmulPreferenceDestroy: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    pub(crate) cublasLtMatmulPreferenceSetAttribute:
        Option<unsafe extern "C" fn(*mut c_void, i32, *mut c_void, usize) -> i32>,
    pub(crate) cublasLtMatmulAlgoGetHeuristic: Option<
        unsafe extern "C" fn(
            *mut c_void,
            *mut c_void,
            *mut c_void,
            *mut c_void,
            *mut c_void,
            *mut c_void,
            *mut c_void,
            i32,
            *mut cublasLtMatmulHeuristicResult,
            *mut i32,
        ) -> i32,
    >,
    pub(crate) cublasLtMatmul: Option<MatrixMultiply>,
    pub(crate) dev: i32,
    pub(crate) ctx: *mut c_void,
    pub(crate) stream: *mut c_void,
    pub(crate) r#mod: *mut c_void,
    pub(crate) cublasLt: *mut c_void,
    pub(crate) fn_embed: *mut c_void,
    pub(crate) fn_rmsnorm: *mut c_void,
    pub(crate) fn_res_rmsnorm: *mut c_void,
    pub(crate) fn_swiglu: *mut c_void,
    pub(crate) fn_absmax_init: *mut c_void,
    pub(crate) fn_bf16_absmax: *mut c_void,
    pub(crate) fn_bf16_to_fp8: *mut c_void,
    pub(crate) fn_rope_kv: *mut c_void,
    pub(crate) fn_gqa_flash: *mut c_void,
    pub(crate) fn_topk_step: *mut c_void,
    pub(crate) fn_inc_step_pos: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct LtPlan {
    pub(crate) valid: bool,
    pub(crate) B: i32,
    pub(crate) N: i32,
    pub(crate) K: i32,
    pub(crate) is_fp8: i32,
    pub(crate) opDesc: *mut c_void,
    pub(crate) aDesc: *mut c_void,
    pub(crate) bDesc: *mut c_void,
    pub(crate) cDesc: *mut c_void,
    pub(crate) algo: cublasLtMatmulAlgo,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct GpuLayer {
    pub(crate) in_ln: u64,
    pub(crate) post_ln: u64,
    pub(crate) qkv_w: u64,
    pub(crate) qkv_b: u64,
    pub(crate) o_w: u64,
    pub(crate) gu_w: u64,
    pub(crate) down_w: u64,
    pub(crate) qkv_sc: u64,
    pub(crate) o_sc: u64,
    pub(crate) gu_sc: u64,
    pub(crate) down_sc: u64,
    pub(crate) op_qkv: *mut c_void,
    pub(crate) op_o: *mut c_void,
    pub(crate) op_gu: *mut c_void,
    pub(crate) op_down: *mut c_void,
}

#[repr(C)]
pub(crate) struct GpuModel {
    pub(crate) loaded: bool,
    pub(crate) snapshot_dir: [i8; 512],
    pub(crate) use_fp8: i32,
    pub(crate) cfg: QwenCfg,
    pub(crate) bpe: Option<alloc::boxed::Box<Vocabulary>>,
    pub(crate) embed_w: u64,
    pub(crate) lm_head_w: u64,
    pub(crate) tied_head: bool,
    pub(crate) final_ln: u64,
    pub(crate) layers: *mut GpuLayer,
    pub(crate) max_rope: i32,
    pub(crate) cos_tbl: u64,
    pub(crate) sin_tbl: u64,
    pub(crate) alloc_B: i32,
    pub(crate) alloc_seq: i32,
    pub(crate) d_x: u64,
    pub(crate) d_norm: u64,
    pub(crate) d_qkv: u64,
    pub(crate) d_q: u64,
    pub(crate) d_attn: u64,
    pub(crate) d_o: u64,
    pub(crate) d_gu: u64,
    pub(crate) d_act: u64,
    pub(crate) d_down: u64,
    pub(crate) d_logits: u64,
    pub(crate) d_fp8_act: u64,
    pub(crate) d_act_amax_u32: u64,
    pub(crate) d_act_scale: u64,
    pub(crate) d_k_cache: *mut u64,
    pub(crate) d_v_cache: *mut u64,
    pub(crate) d_step: u64,
    pub(crate) d_pos: u64,
    pub(crate) d_cur_toks: u64,
    pub(crate) plan_B: i32,
    pub(crate) plans: [LtPlan; 5],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct WeightPart {
    pub(crate) tensor: *mut StTensor,
    pub(crate) count: usize,
}
// NVRTC compiles these kernels only when the GPU is first used.
const CUDA_KERNELS: *mut i8 =
    concat!(include_str!(concat!(env!("OUT_DIR"), "/kernels.cu")), "\0").as_ptr() as *mut i8;
static mut g_cu: CudaApi = unsafe { core::mem::zeroed() };
static mut g_mod: GpuModel = unsafe { core::mem::zeroed() };
#[cfg(windows)]
static mut neural_lock: _RTL_SRWLOCK = unsafe { core::mem::zeroed() };
#[cfg(target_os = "linux")]
static mut neural_lock: pthread_mutex_t = libc::PTHREAD_MUTEX_INITIALIZER;

#[cfg(windows)]
static mut cuda_ready: i32 = 0;

#[cfg(windows)]
unsafe fn lock_neural() {
    AcquireSRWLockExclusive(&raw mut neural_lock);
}

#[cfg(target_os = "linux")]
unsafe fn lock_neural() {
    pthread_mutex_lock(&raw mut neural_lock);
}

#[cfg(windows)]
unsafe fn unlock_neural() {
    ReleaseSRWLockExclusive(&raw mut neural_lock);
}

#[cfg(target_os = "linux")]
unsafe fn unlock_neural() {
    pthread_mutex_unlock(&raw mut neural_lock);
}

/// Opens one of the optional libraries in cuda_rt beside the program, by its full path.
/// With a bare name Windows also looks in the current folder and on PATH.
#[cfg(windows)]
unsafe fn open_gpu_library(name: *mut u16) -> *mut HINSTANCE__ {
    let mut exe = [0u16; 1024];
    let n = GetModuleFileNameW(ptr::null_mut(), exe.as_mut_ptr(), exe.len() as u32) as usize;
    if n >= exe.len() {
        return ptr::null_mut();
    }
    let Some(slash) = exe[..n].iter().rposition(|&c| c == u16::from(b'\\')) else {
        return ptr::null_mut();
    };
    exe[slash] = 0;
    let mut path = [0u16; 1088];
    let _ = swprintf!(
        path.as_mut_ptr(),
        path.len(),
        wide!("%s\\cuda_rt\\%s"),
        exe.as_mut_ptr(),
        name
    );
    // Whatever the library needs must be in the same folder or part of Windows.
    LoadLibraryExW(path.as_mut_ptr(), ptr::null_mut(), 0x100 | 0x800)
}

/// NVRTC opens its built-ins by their bare name when it compiles. Once they are open,
/// Windows hands out that copy and does not search for the name.
#[cfg(windows)]
unsafe fn open_nvrtc_builtins(nvrtc: *mut HINSTANCE__) -> bool {
    let version = get_symbol(nvrtc, cstr!("nvrtcVersion"));
    if version.is_null() {
        return false;
    }
    let version: unsafe extern "C" fn(*mut i32, *mut i32) -> i32 = core::mem::transmute(version);
    let (mut major, mut minor) = (0, 0);
    let mut name = [0u16; 64];
    if version(&mut major, &mut minor) != 0 {
        return false;
    }
    let _ = swprintf!(
        name.as_mut_ptr(),
        name.len(),
        wide!("nvrtc-builtins64_%d%d.dll"),
        major,
        minor
    );
    !open_gpu_library(name.as_mut_ptr()).is_null()
}

unsafe fn cuda_init_once() -> bool {
    if g_cu.probed {
        return g_cu.ok;
    }
    g_cu.probed = true;
    #[cfg(windows)]
    {
        // The NVIDIA driver installs this one in System32. Look nowhere else.
        g_cu.h_cuda = LoadLibraryExW(wide!("nvcuda.dll"), ptr::null_mut(), 0x800);
        if g_cu.h_cuda.is_null() {
            return false;
        }
        g_cu.h_nvrtc = open_gpu_library(wide!("nvrtc64_120_0.dll"));
        if g_cu.h_nvrtc.is_null() || !open_nvrtc_builtins(g_cu.h_nvrtc) {
            return false;
        }
        g_cu.h_cublasLt = open_gpu_library(wide!("cublasLt64_12.dll"));
    }
    #[cfg(target_os = "linux")]
    {
        g_cu.h_cuda = dlopen(cstr!("libcuda.so.1"), 1);
        if g_cu.h_cuda.is_null() {
            return false;
        }
        g_cu.h_nvrtc = dlopen(cstr!("libnvrtc.so.12"), 1);
        if g_cu.h_nvrtc.is_null() {
            g_cu.h_nvrtc = dlopen(cstr!("libnvrtc.so"), 1);
        }
        g_cu.h_cublasLt = dlopen(cstr!("libcublasLt.so.12"), 1);
        if g_cu.h_cublasLt.is_null() {
            g_cu.h_cublasLt = dlopen(cstr!("libcublasLt.so"), 1);
        }
    }
    if g_cu.h_nvrtc.is_null() || g_cu.h_cublasLt.is_null() {
        return false;
    }
    // Each field has the ABI of its driver entry point. Missing optional
    // graph APIs leave a null Option so the ordinary stream path still works.
    macro_rules! load {
        ($lib:ident, $field:ident, $name:literal, $required:expr) => {{
            let sym = get_symbol(g_cu.$lib, cstr!($name));
            if $required && sym.is_null() {
                fprintf!(
                    error_stream(),
                    cstr!("[KRAM CUDA] Missing symbol: %s\n"),
                    cstr!($name)
                );
                return false;
            }
            // The selected table field supplies the exact driver signature.
            #[allow(clippy::missing_transmute_annotations)]
            let function = core::mem::transmute::<*mut c_void, _>(sym);
            g_cu.$field = function;
        }};
    }
    load!(h_cuda, cuInit, "cuInit", true);
    load!(h_cuda, cuDeviceGet, "cuDeviceGet", true);
    load!(h_cuda, cuCtxCreate, "cuCtxCreate_v2", true);
    load!(h_cuda, cuCtxDestroy, "cuCtxDestroy_v2", true);
    load!(h_cuda, cuCtxSetCurrent, "cuCtxSetCurrent", true);
    load!(h_cuda, cuMemAlloc, "cuMemAlloc_v2", true);
    load!(h_cuda, cuMemFree, "cuMemFree_v2", true);
    load!(h_cuda, cuMemsetD8, "cuMemsetD8_v2", true);
    load!(h_cuda, cuMemcpyHtoD, "cuMemcpyHtoD_v2", true);
    load!(h_cuda, cuMemcpyDtoH, "cuMemcpyDtoH_v2", true);
    load!(h_cuda, cuStreamCreate, "cuStreamCreate", true);
    load!(h_cuda, cuStreamDestroy, "cuStreamDestroy_v2", true);
    load!(h_cuda, cuStreamSynchronize, "cuStreamSynchronize", true);
    load!(h_cuda, cuModuleLoadData, "cuModuleLoadData", true);
    load!(h_cuda, cuModuleUnload, "cuModuleUnload", true);
    load!(h_cuda, cuModuleGetFunction, "cuModuleGetFunction", true);
    load!(h_cuda, cuLaunchKernel, "cuLaunchKernel", true);
    load!(
        h_cuda,
        cuStreamBeginCapture,
        "cuStreamBeginCapture_v2",
        false
    );
    load!(h_cuda, cuStreamEndCapture, "cuStreamEndCapture", true);
    load!(
        h_cuda,
        cuGraphInstantiateWithFlags,
        "cuGraphInstantiateWithFlags",
        false
    );
    load!(h_cuda, cuGraphLaunch, "cuGraphLaunch", true);
    load!(h_cuda, cuGraphDestroy, "cuGraphDestroy", true);
    load!(h_cuda, cuGraphExecDestroy, "cuGraphExecDestroy", true);
    load!(h_nvrtc, nvrtcCreateProgram, "nvrtcCreateProgram", true);
    load!(h_nvrtc, nvrtcCompileProgram, "nvrtcCompileProgram", true);
    load!(h_nvrtc, nvrtcGetPTXSize, "nvrtcGetPTXSize", true);
    load!(h_nvrtc, nvrtcGetPTX, "nvrtcGetPTX", true);
    load!(
        h_nvrtc,
        nvrtcGetProgramLogSize,
        "nvrtcGetProgramLogSize",
        true
    );
    load!(h_nvrtc, nvrtcGetProgramLog, "nvrtcGetProgramLog", true);
    load!(h_nvrtc, nvrtcDestroyProgram, "nvrtcDestroyProgram", true);
    load!(h_cublasLt, cublasLtCreate, "cublasLtCreate", true);
    load!(h_cublasLt, cublasLtDestroy, "cublasLtDestroy", true);
    load!(
        h_cublasLt,
        cublasLtMatmulDescCreate,
        "cublasLtMatmulDescCreate",
        true
    );
    load!(
        h_cublasLt,
        cublasLtMatmulDescDestroy,
        "cublasLtMatmulDescDestroy",
        true
    );
    load!(
        h_cublasLt,
        cublasLtMatmulDescSetAttribute,
        "cublasLtMatmulDescSetAttribute",
        true
    );
    load!(
        h_cublasLt,
        cublasLtMatrixLayoutCreate,
        "cublasLtMatrixLayoutCreate",
        true
    );
    load!(
        h_cublasLt,
        cublasLtMatrixLayoutDestroy,
        "cublasLtMatrixLayoutDestroy",
        true
    );
    load!(
        h_cublasLt,
        cublasLtMatmulPreferenceCreate,
        "cublasLtMatmulPreferenceCreate",
        true
    );
    load!(
        h_cublasLt,
        cublasLtMatmulPreferenceDestroy,
        "cublasLtMatmulPreferenceDestroy",
        true
    );
    load!(
        h_cublasLt,
        cublasLtMatmulPreferenceSetAttribute,
        "cublasLtMatmulPreferenceSetAttribute",
        true
    );
    load!(
        h_cublasLt,
        cublasLtMatmulAlgoGetHeuristic,
        "cublasLtMatmulAlgoGetHeuristic",
        true
    );
    load!(h_cublasLt, cublasLtMatmul, "cublasLtMatmul", true);

    if (g_cu.cuInit).unwrap()(0u32) != 0 {
        return false;
    }
    if (g_cu.cuDeviceGet).unwrap()(&raw mut g_cu.dev, 0) != 0 {
        return false;
    }
    if (g_cu.cuCtxCreate).unwrap()(&raw mut g_cu.ctx, 0u32, g_cu.dev) != 0 {
        return false;
    }
    if (g_cu.cuStreamCreate).unwrap()(&raw mut g_cu.stream, 0u32) != 0 {
        return false;
    }
    if (g_cu.cublasLtCreate).unwrap()(&raw mut g_cu.cublasLt) != 0 {
        return false;
    }
    // Compile the embedded kernels and keep only the loaded CUDA module.
    let mut prog = ptr::null_mut();
    if (g_cu.nvrtcCreateProgram).unwrap()(
        &mut prog,
        CUDA_KERNELS,
        cstr!("kram_kernels.cu"),
        0,
        ptr::null_mut(),
        ptr::null_mut(),
    ) != 0
    {
        return false;
    }
    let mut opts = [
        cstr!("--gpu-architecture=compute_89"),
        cstr!("--use_fast_math"),
    ];
    let status = (g_cu.nvrtcCompileProgram).unwrap()(prog, opts.len() as i32, opts.as_mut_ptr());
    if status != 0 {
        let mut size = 0;
        if (g_cu.nvrtcGetProgramLogSize).unwrap()(prog, &mut size) == 0 && size > 0 {
            let mut log = alloc::vec![0i8; size];
            if (g_cu.nvrtcGetProgramLog).unwrap()(prog, log.as_mut_ptr()) == 0 {
                fprintf!(
                    error_stream(),
                    cstr!("[KRAM NVRTC ERROR]\n%s\n"),
                    log.as_mut_ptr()
                );
            }
        }
        (g_cu.nvrtcDestroyProgram).unwrap()(&mut prog);
        return false;
    }
    let mut size = 0;
    if (g_cu.nvrtcGetPTXSize).unwrap()(prog, &mut size) != 0 || size == 0 {
        (g_cu.nvrtcDestroyProgram).unwrap()(&mut prog);
        return false;
    }
    let mut ptx = alloc::vec![0i8; size];
    let status = (g_cu.nvrtcGetPTX).unwrap()(prog, ptx.as_mut_ptr());
    (g_cu.nvrtcDestroyProgram).unwrap()(&mut prog);
    if status != 0 {
        return false;
    }
    let status = (g_cu.cuModuleLoadData).unwrap()(&raw mut g_cu.r#mod, ptx.as_mut_ptr().cast());
    if status != 0 {
        fprintf!(
            error_stream(),
            cstr!("[KRAM CUDA] cuModuleLoadData failed: %d\n"),
            status
        );
        return false;
    }
    macro_rules! kernel {
        ($field:ident, $name:literal) => {
            if (g_cu.cuModuleGetFunction).unwrap()(&raw mut g_cu.$field, g_cu.r#mod, cstr!($name))
                != 0
            {
                fprintf!(
                    error_stream(),
                    cstr!("[KRAM CUDA] Kernel not found: %s\n"),
                    cstr!($name)
                );
                return false;
            }
        };
    }
    kernel!(fn_embed, "k_embed_lookup");
    kernel!(fn_rmsnorm, "k_rmsnorm");
    kernel!(fn_res_rmsnorm, "k_residual_rmsnorm");
    kernel!(fn_swiglu, "k_swiglu");
    kernel!(fn_absmax_init, "k_absmax_init");
    kernel!(fn_bf16_absmax, "k_bf16_absmax");
    kernel!(fn_bf16_to_fp8, "k_bf16_to_fp8");
    kernel!(fn_rope_kv, "k_rope_kv_write");
    kernel!(fn_gqa_flash, "k_gqa_flash_decode");
    kernel!(fn_topk_step, "k_topk_cdf_and_step");
    kernel!(fn_inc_step_pos, "k_inc_step_pos");

    g_cu.ok = true;
    #[cfg(windows)]
    _InterlockedExchange(&raw mut cuda_ready, 1);
    true
}

#[cfg(windows)]
pub(crate) unsafe fn kram_neural_available() -> bool {
    // About calls this while painting. Never wait for a preview or an encode.
    if TryAcquireSRWLockExclusive(&raw mut neural_lock) == 0 {
        return _InterlockedCompareExchange(&raw mut cuda_ready, 0, 0) != 0;
    }
    let ok: bool = cuda_init_once();
    unlock_neural();
    ok
}

#[cfg(target_os = "linux")]
pub(crate) unsafe fn kram_neural_available() -> bool {
    lock_neural();
    let ok: bool = cuda_init_once();
    unlock_neural();
    ok
}

unsafe fn upload_weight(
    buf: *mut u8,
    parts: *mut WeightPart,
    count: usize,
    optional: bool,
    out_w: *mut u64,
    out_scale: *mut u64,
) -> bool {
    let mut nelems: usize = 0;
    for i in 0..count {
        let t: *mut StTensor = (*parts.wrapping_add(i)).tensor;
        if (*parts.wrapping_add(i)).count == 0
            || (*parts.wrapping_add(i)).count > (u64::MAX / 2u64 - nelems as u64) as usize
            || (if !t.is_null() {
                ((*t).nbytes != (2usize * (*parts.wrapping_add(i)).count) as u64) as i32
            } else {
                !optional as i32
            }) != 0
        {
            return false;
        }
        nelems += (*parts.wrapping_add(i)).count;
    }
    // The FP8 kernels advance a signed index by up to 1024 blocks of 256.
    if !out_scale.is_null() && nelems > (2147483647 - 1024 * 256) as usize {
        return false;
    }
    let mut d_tmp: u64 = 0;
    let mut d_fp8: u64 = 0;
    let mut d_sc: u64 = 0;
    let mut d_am: u64 = 0;
    if (g_cu.cuMemAlloc).unwrap()(&raw mut d_tmp, nelems * 2usize) != 0 {
        return false;
    }
    let mut dst: u64 = d_tmp;
    'fail: {
        'cycle2: for i in 0..count {
            let t: *mut StTensor = (*parts.wrapping_add(i)).tensor;
            let mut left: usize = (*parts.wrapping_add(i)).count * 2usize;
            if t.is_null() {
                // Missing projection biases are zero.
                if (g_cu.cuMemsetD8).unwrap()(dst, 0u8, left) != 0 {
                    break 'fail;
                }
                dst += left as u64;
                continue 'cycle2;
            }
            if _fseeki64((*t).file, (*t).data_off, 0) != 0 {
                break 'fail;
            }
            while left != 0 {
                let n: usize = if left < (4u32 * 1024u32 * 1024u32) as usize {
                    left
                } else {
                    (4u32 * 1024u32 * 1024u32) as usize
                };
                if fread(buf.cast::<c_void>(), 1usize, n, (*t).file) != n
                    || (g_cu.cuMemcpyHtoD).unwrap()(dst, buf.cast::<c_void>(), n) != 0
                {
                    break 'fail;
                }
                dst += n as u64;
                left -= n;
            }
        }
        if out_scale.is_null() {
            *out_w = d_tmp;
            return true;
        }
        if (g_cu.cuMemAlloc).unwrap()(&raw mut d_fp8, nelems) != 0
            || (g_cu.cuMemAlloc).unwrap()(&raw mut d_sc, size_of::<f32>()) != 0
            || (g_cu.cuMemAlloc).unwrap()(&raw mut d_am, size_of::<u32>()) != 0
        {
            break 'fail;
        }
        let mut N: i32 = nelems as i32;
        let mut grid: u32 = nelems.div_ceil(256usize) as u32;
        if grid > 1024u32 {
            grid = 1024u32;
        }
        let mut a0: [*mut c_void; 1] = [&raw mut d_am as *mut c_void];
        let mut a1: [*mut c_void; 3] = [
            &raw mut d_tmp as *mut c_void,
            &raw mut N as *mut c_void,
            &raw mut d_am as *mut c_void,
        ];
        let mut a2: [*mut c_void; 5] = [
            &raw mut d_tmp as *mut c_void,
            &raw mut d_fp8 as *mut c_void,
            &raw mut N as *mut c_void,
            &raw mut d_am as *mut c_void,
            &raw mut d_sc as *mut c_void,
        ];
        if (g_cu.cuLaunchKernel).unwrap()(
            g_cu.fn_absmax_init,
            1u32,
            1u32,
            1u32,
            1u32,
            1u32,
            1u32,
            0u32,
            g_cu.stream,
            &raw mut a0 as *mut *mut c_void,
            ptr::null_mut::<*mut c_void>(),
        ) != 0
            || (g_cu.cuLaunchKernel).unwrap()(
                g_cu.fn_bf16_absmax,
                grid,
                1u32,
                1u32,
                256u32,
                1u32,
                1u32,
                0u32,
                g_cu.stream,
                &raw mut a1 as *mut *mut c_void,
                ptr::null_mut::<*mut c_void>(),
            ) != 0
            || (g_cu.cuLaunchKernel).unwrap()(
                g_cu.fn_bf16_to_fp8,
                grid,
                1u32,
                1u32,
                256u32,
                1u32,
                1u32,
                0u32,
                g_cu.stream,
                &raw mut a2 as *mut *mut c_void,
                ptr::null_mut::<*mut c_void>(),
            ) != 0
            || (g_cu.cuStreamSynchronize).unwrap()(g_cu.stream) != 0
        {
            break 'fail;
        }
        (g_cu.cuMemFree).unwrap()(d_tmp);
        (g_cu.cuMemFree).unwrap()(d_am);
        *out_w = d_fp8;
        *out_scale = d_sc;
        return true;
    }
    (g_cu.cuMemFree).unwrap()(d_tmp);
    if d_fp8 != 0 {
        (g_cu.cuMemFree).unwrap()(d_fp8);
    }
    if d_sc != 0 {
        (g_cu.cuMemFree).unwrap()(d_sc);
    }
    if d_am != 0 {
        (g_cu.cuMemFree).unwrap()(d_am);
    }
    false
}

unsafe fn upload_tensor(
    buf: *mut u8,
    t: *mut StTensor,
    elems: usize,
    out_w: *mut u64,
    out_scale: *mut u64,
) -> bool {
    let mut part: WeightPart = WeightPart {
        tensor: t,
        count: elems,
    };
    upload_weight(buf, &raw mut part, 1usize, false, out_w, out_scale)
}

unsafe fn layer_tensor(w: *mut QwenWeights, layer: i32, suffix: *mut i8) -> *mut StTensor {
    let mut name: [i8; 128] = [0; 128];
    snprintf!(
        &raw mut name as *mut i8,
        size_of::<[i8; 128]>(),
        cstr!("model.layers.%d.%s"),
        layer,
        suffix
    );
    qwen_tensor(w, name.as_mut_ptr())
}

unsafe fn free_lt_plans(m: *mut GpuModel) {
    for i in 0..5 {
        if !(*(&raw mut (*m).plans as *mut LtPlan).wrapping_offset(i as isize))
            .opDesc
            .is_null()
        {
            (g_cu.cublasLtMatmulDescDestroy).unwrap()(
                (*(&raw mut (*m).plans as *mut LtPlan).wrapping_offset(i as isize)).opDesc,
            );
        }
        if !(*(&raw mut (*m).plans as *mut LtPlan).wrapping_offset(i as isize))
            .aDesc
            .is_null()
        {
            (g_cu.cublasLtMatrixLayoutDestroy).unwrap()(
                (*(&raw mut (*m).plans as *mut LtPlan).wrapping_offset(i as isize)).aDesc,
            );
        }
        if !(*(&raw mut (*m).plans as *mut LtPlan).wrapping_offset(i as isize))
            .bDesc
            .is_null()
        {
            (g_cu.cublasLtMatrixLayoutDestroy).unwrap()(
                (*(&raw mut (*m).plans as *mut LtPlan).wrapping_offset(i as isize)).bDesc,
            );
        }
        if !(*(&raw mut (*m).plans as *mut LtPlan).wrapping_offset(i as isize))
            .cDesc
            .is_null()
        {
            (g_cu.cublasLtMatrixLayoutDestroy).unwrap()(
                (*(&raw mut (*m).plans as *mut LtPlan).wrapping_offset(i as isize)).cDesc,
            );
        }
        memset(
            (&raw mut (*m).plans as *mut LtPlan).wrapping_offset(i as isize) as *mut c_void,
            0,
            size_of::<LtPlan>(),
        );
    }
    if !(*m).layers.is_null() {
        {
            let mut l: i32 = 0;
            while l < (*m).cfg.num_layers {
                let L: *mut GpuLayer = (*m).layers.wrapping_offset(l as isize);
                if !(*L).op_qkv.is_null() {
                    (g_cu.cublasLtMatmulDescDestroy).unwrap()((*L).op_qkv);
                    (*L).op_qkv = ptr::null_mut::<c_void>();
                }
                if !(*L).op_o.is_null() {
                    (g_cu.cublasLtMatmulDescDestroy).unwrap()((*L).op_o);
                    (*L).op_o = ptr::null_mut::<c_void>();
                }
                if !(*L).op_gu.is_null() {
                    (g_cu.cublasLtMatmulDescDestroy).unwrap()((*L).op_gu);
                    (*L).op_gu = ptr::null_mut::<c_void>();
                }
                if !(*L).op_down.is_null() {
                    (g_cu.cublasLtMatmulDescDestroy).unwrap()((*L).op_down);
                    (*L).op_down = ptr::null_mut::<c_void>();
                }
                l += 1;
            }
        }
    }
    (*m).plan_B = 0;
}

unsafe fn make_op_desc(is_fp8: i32, d_W_sc: u64, d_act_sc: u64) -> *mut c_void {
    let mut d: *mut c_void = ptr::null_mut::<c_void>();
    (g_cu.cublasLtMatmulDescCreate).unwrap()(&raw mut d, 68, 0);
    let mut opT: i32 = 1;
    let mut opN: i32 = 0;
    (g_cu.cublasLtMatmulDescSetAttribute).unwrap()(
        d,
        3,
        &raw mut opT as *mut c_void,
        size_of::<i32>(),
    );
    (g_cu.cublasLtMatmulDescSetAttribute).unwrap()(
        d,
        4,
        &raw mut opN as *mut c_void,
        size_of::<i32>(),
    );
    if is_fp8 != 0 {
        let mut fast_acc: i8 = 1;
        let mut scA: *mut c_void = d_W_sc as *mut c_void;
        let mut scB: *mut c_void = d_act_sc as *mut c_void;
        (g_cu.cublasLtMatmulDescSetAttribute).unwrap()(
            d,
            17,
            &raw mut scA as *mut c_void,
            size_of::<*mut c_void>(),
        );
        (g_cu.cublasLtMatmulDescSetAttribute).unwrap()(
            d,
            18,
            &raw mut scB as *mut c_void,
            size_of::<*mut c_void>(),
        );
        (g_cu.cublasLtMatmulDescSetAttribute).unwrap()(
            d,
            25,
            &raw mut fast_acc as *mut c_void,
            size_of::<i8>(),
        );
    }
    d
}

unsafe fn build_lt_plan(
    pl: *mut LtPlan,
    B: i32,
    N: i32,
    K: i32,
    is_fp8: i32,
    sample_w_sc: u64,
    act_sc: u64,
) -> bool {
    memset(pl.cast::<c_void>(), 0, size_of::<LtPlan>());
    (*pl).B = B;
    (*pl).N = N;
    (*pl).K = K;
    (*pl).is_fp8 = is_fp8;
    (*pl).opDesc = make_op_desc(is_fp8, sample_w_sc, act_sc);
    let in_type: i32 = if is_fp8 != 0 { 28 } else { 14 };
    (g_cu.cublasLtMatrixLayoutCreate).unwrap()(
        &raw mut (*pl).aDesc,
        in_type,
        K as u64,
        N as u64,
        K as i64,
    );
    (g_cu.cublasLtMatrixLayoutCreate).unwrap()(
        &raw mut (*pl).bDesc,
        in_type,
        K as u64,
        B as u64,
        K as i64,
    );
    (g_cu.cublasLtMatrixLayoutCreate).unwrap()(
        &raw mut (*pl).cDesc,
        14,
        N as u64,
        B as u64,
        N as i64,
    );
    let mut pref: *mut c_void = ptr::null_mut::<c_void>();
    (g_cu.cublasLtMatmulPreferenceCreate).unwrap()(&raw mut pref);
    let mut max_ws: u64 = 0;
    // 0 workspace + REDUCTION_SCHEME_NONE = 100% deterministic non-split-K Tensor Cores!
    let mut red_mask: u32 = 0;
    (g_cu.cublasLtMatmulPreferenceSetAttribute).unwrap()(
        pref,
        1,
        &raw mut max_ws as *mut c_void,
        size_of::<u64>(),
    );
    (g_cu.cublasLtMatmulPreferenceSetAttribute).unwrap()(
        pref,
        2,
        &raw mut red_mask as *mut c_void,
        size_of::<u32>(),
    );
    let mut heur: cublasLtMatmulHeuristicResult = unsafe { core::mem::zeroed() };
    let mut returned: i32 = 0;
    let st: i32 = (g_cu.cublasLtMatmulAlgoGetHeuristic).unwrap()(
        g_cu.cublasLt,
        (*pl).opDesc,
        (*pl).aDesc,
        (*pl).bDesc,
        (*pl).cDesc,
        (*pl).cDesc,
        pref,
        1,
        &raw mut heur,
        &raw mut returned,
    );
    (g_cu.cublasLtMatmulPreferenceDestroy).unwrap()(pref);
    if st == 0 && returned > 0 {
        (*pl).algo = heur.algo;
        (*pl).valid = true;
        return true;
    }
    fprintf!(
        error_stream(),
        cstr!("[KRAM CUDA] cublasLt heuristic failed for B=%d N=%d K=%d fp8=%d (st=%d ret=%d)\n"),
        B,
        N,
        K,
        is_fp8,
        st,
        returned
    );
    false
}

unsafe fn ensure_lt_plans(m: *mut GpuModel, B: i32) -> bool {
    if (*m).plan_B == B && (*m).plans[0].valid {
        return true;
    }
    free_lt_plans(m);
    let H: i32 = (*m).cfg.hidden_size;
    let I: i32 = (*m).cfg.intermediate_size;
    let V: i32 = (*m).cfg.vocab_size;
    let qkv_dim: i32 =
        (*m).cfg.num_q_heads * (*m).cfg.head_dim + 2 * (*m).cfg.num_kv_heads * (*m).cfg.head_dim;
    let mut ok: bool = true;
    ok &= build_lt_plan(
        &raw mut (*m).plans[0],
        B,
        qkv_dim,
        H,
        (*m).use_fp8,
        (*(*m).layers).qkv_sc,
        (*m).d_act_scale,
    );
    ok &= build_lt_plan(
        &raw mut (*m).plans[1],
        B,
        H,
        H,
        (*m).use_fp8,
        (*(*m).layers).o_sc,
        (*m).d_act_scale,
    );
    ok &= build_lt_plan(
        &raw mut (*m).plans[2],
        B,
        2 * I,
        H,
        (*m).use_fp8,
        (*(*m).layers).gu_sc,
        (*m).d_act_scale,
    );
    ok &= build_lt_plan(
        &raw mut (*m).plans[3],
        B,
        H,
        I,
        (*m).use_fp8,
        (*(*m).layers).down_sc,
        (*m).d_act_scale,
    );
    ok &= build_lt_plan(&raw mut (*m).plans[4], B, V, H, 0, 0u64, 0u64);
    // LM head ALWAYS deterministic BF16!
    if !ok {
        free_lt_plans(m);
        return false;
    }
    {
        let mut l: i32 = 0;
        while l < (*m).cfg.num_layers {
            let L: *mut GpuLayer = (*m).layers.wrapping_offset(l as isize);
            (*L).op_qkv = make_op_desc((*m).use_fp8, (*L).qkv_sc, (*m).d_act_scale);
            (*L).op_o = make_op_desc((*m).use_fp8, (*L).o_sc, (*m).d_act_scale);
            (*L).op_gu = make_op_desc((*m).use_fp8, (*L).gu_sc, (*m).d_act_scale);
            (*L).op_down = make_op_desc((*m).use_fp8, (*L).down_sc, (*m).d_act_scale);
            l += 1;
        }
    }
    (*m).plan_B = B;
    true
}

unsafe fn free_scratch(model: *mut GpuModel) {
    free_lt_plans(model);
    let m = &mut *model;
    let release = g_cu.cuMemFree.unwrap();
    // d_logits owns the storage for the transient layer outputs.
    for addr in [
        &mut m.d_x,
        &mut m.d_norm,
        &mut m.d_logits,
        &mut m.d_act_amax_u32,
        &mut m.d_act_scale,
        &mut m.d_step,
        &mut m.d_pos,
        &mut m.d_cur_toks,
    ] {
        if *addr != 0 {
            release(core::mem::take(addr));
        }
    }
    for cache in [&mut m.d_k_cache, &mut m.d_v_cache] {
        if !cache.is_null() {
            for layer in 0..m.cfg.num_layers as usize {
                let addr = *(*cache).add(layer);
                if addr != 0 {
                    release(addr);
                }
            }
            free((*cache).cast());
            *cache = ptr::null_mut();
        }
    }
    m.d_qkv = 0;
    m.d_q = 0;
    m.d_attn = 0;
    m.d_o = 0;
    m.d_gu = 0;
    m.d_act = 0;
    m.d_down = 0;
    m.d_fp8_act = 0;
    m.alloc_B = 0;
    m.alloc_seq = 0;
}

unsafe fn unload_model(m: *mut GpuModel) {
    free_scratch(m);
    if (*m).embed_w != 0 {
        (g_cu.cuMemFree).unwrap()((*m).embed_w);
    }
    if !(*m).tied_head && (*m).lm_head_w != 0 {
        (g_cu.cuMemFree).unwrap()((*m).lm_head_w);
    }
    if (*m).final_ln != 0 {
        (g_cu.cuMemFree).unwrap()((*m).final_ln);
    }
    if (*m).cos_tbl != 0 {
        (g_cu.cuMemFree).unwrap()((*m).cos_tbl);
    }
    if (*m).sin_tbl != 0 {
        (g_cu.cuMemFree).unwrap()((*m).sin_tbl);
    }
    if !(*m).layers.is_null() {
        {
            let mut l: i32 = 0;
            while l < (*m).cfg.num_layers {
                let L: *mut GpuLayer = (*m).layers.wrapping_offset(l as isize);
                if (*L).in_ln != 0 {
                    (g_cu.cuMemFree).unwrap()((*L).in_ln);
                }
                if (*L).post_ln != 0 {
                    (g_cu.cuMemFree).unwrap()((*L).post_ln);
                }
                if (*L).qkv_w != 0 {
                    (g_cu.cuMemFree).unwrap()((*L).qkv_w);
                }
                if (*L).qkv_b != 0 {
                    (g_cu.cuMemFree).unwrap()((*L).qkv_b);
                }
                if (*L).o_w != 0 {
                    (g_cu.cuMemFree).unwrap()((*L).o_w);
                }
                if (*L).gu_w != 0 {
                    (g_cu.cuMemFree).unwrap()((*L).gu_w);
                }
                if (*L).down_w != 0 {
                    (g_cu.cuMemFree).unwrap()((*L).down_w);
                }
                if (*L).qkv_sc != 0 {
                    (g_cu.cuMemFree).unwrap()((*L).qkv_sc);
                }
                if (*L).o_sc != 0 {
                    (g_cu.cuMemFree).unwrap()((*L).o_sc);
                }
                if (*L).gu_sc != 0 {
                    (g_cu.cuMemFree).unwrap()((*L).gu_sc);
                }
                if (*L).down_sc != 0 {
                    (g_cu.cuMemFree).unwrap()((*L).down_sc);
                }
                l += 1;
            }
        }
        free((*m).layers as *mut c_void);
    }
    (*m).bpe = None;
    memset(m.cast::<c_void>(), 0, size_of::<GpuModel>());
}

unsafe fn ensure_model_loaded(model_spec: *mut i8, use_fp8: i32) -> bool {
    let mut snap: [i8; 512] = [0; 512];
    if !qwen_resolve_snapshot(model_spec, snap.as_mut_ptr()) {
        fprintf!(
            error_stream(),
            cstr!("[KRAM Neural] Cannot locate model snapshot for: %s\n"),
            model_spec
        );
        return false;
    }
    if !cuda_init_once() || (g_cu.cuCtxSetCurrent).unwrap()(g_cu.ctx) != 0 {
        return false;
    }
    if g_mod.loaded
        && strcmp(&raw mut g_mod.snapshot_dir as *mut i8, snap.as_mut_ptr()) == 0
        && g_mod.use_fp8 == use_fp8
    {
        return true;
    }
    unload_model(&raw mut g_mod);
    let t0: f64 = kram_now_sec();
    let mut tok_path: [i8; 600] = [0; 600];
    snprintf!(
        &raw mut tok_path as *mut i8,
        size_of::<[i8; 600]>(),
        cstr!("%s/tokenizer.json"),
        &raw mut snap as *mut i8
    );
    let Some(tokenizer) = load_bpe(tok_path.as_mut_ptr()) else {
        fprintf!(
            error_stream(),
            cstr!("[KRAM Neural] Failed to load tokenizer: %s\n"),
            &raw mut tok_path as *mut i8
        );
        return false;
    };
    g_mod.bpe = Some(tokenizer);
    let mut w: QwenWeights = unsafe { core::mem::zeroed() };
    if !qwen_weights_open(snap.as_mut_ptr(), &raw mut w) {
        fprintf!(
            error_stream(),
            cstr!("[KRAM Neural] Failed to open safetensors in: %s\n"),
            &raw mut snap as *mut i8
        );
        g_mod.bpe = None;
        return false;
    }
    g_mod.cfg = w.cfg;
    snprintf!(
        &raw mut g_mod.snapshot_dir as *mut i8,
        size_of::<[i8; 512]>(),
        cstr!("%s"),
        &raw mut snap as *mut i8
    );
    g_mod.use_fp8 = use_fp8;
    let H: i32 = w.cfg.hidden_size;
    let I: i32 = w.cfg.intermediate_size;
    let V: i32 = w.cfg.vocab_size;
    let Hq: i32 = w.cfg.num_q_heads;
    let Hkv: i32 = w.cfg.num_kv_heads;
    let Dh: i32 = w.cfg.head_dim;
    let qdim: i32 = Hq * Dh;
    let kvdim: i32 = Hkv * Dh;
    let buf: *mut u8 = malloc((4u32 * 1024u32 * 1024u32) as usize).cast::<u8>();
    'fail_load: {
        if buf.is_null() || w.cfg.num_layers as usize > w.n_tensors {
            break 'fail_load;
        }
        let embed: *mut StTensor = qwen_tensor(&raw mut w, cstr!("model.embed_tokens.weight"));
        let head: *mut StTensor = qwen_tensor(&raw mut w, cstr!("lm_head.weight"));
        if !upload_tensor(
            buf,
            embed,
            V as usize * H as usize,
            &raw mut g_mod.embed_w,
            ptr::null_mut::<u64>(),
        ) {
            break 'fail_load;
        }
        g_mod.tied_head = head.is_null();
        if !head.is_null() {
            if !upload_tensor(
                buf,
                head,
                V as usize * H as usize,
                &raw mut g_mod.lm_head_w,
                ptr::null_mut::<u64>(),
            ) {
                break 'fail_load;
            }
        } else {
            g_mod.lm_head_w = g_mod.embed_w;
        }
        if !upload_tensor(
            buf,
            qwen_tensor(&raw mut w, cstr!("model.norm.weight")),
            H as usize,
            &raw mut g_mod.final_ln,
            ptr::null_mut::<u64>(),
        ) {
            break 'fail_load;
        }
        g_mod.layers = calloc(w.cfg.num_layers as usize, size_of::<GpuLayer>()).cast::<GpuLayer>();
        if g_mod.layers.is_null() {
            break 'fail_load;
        }
        {
            let mut l: i32 = 0;
            while l < w.cfg.num_layers {
                let L: *mut GpuLayer = g_mod.layers.wrapping_offset(l as isize);
                let mut qkv: [WeightPart; 3] = [
                    WeightPart {
                        tensor: layer_tensor(&raw mut w, l, cstr!("self_attn.q_proj.weight")),
                        count: qdim as usize * H as usize,
                    },
                    WeightPart {
                        tensor: layer_tensor(&raw mut w, l, cstr!("self_attn.k_proj.weight")),
                        count: kvdim as usize * H as usize,
                    },
                    WeightPart {
                        tensor: layer_tensor(&raw mut w, l, cstr!("self_attn.v_proj.weight")),
                        count: kvdim as usize * H as usize,
                    },
                ];
                let mut bias: [WeightPart; 3] = [
                    WeightPart {
                        tensor: layer_tensor(&raw mut w, l, cstr!("self_attn.q_proj.bias")),
                        count: qdim as usize,
                    },
                    WeightPart {
                        tensor: layer_tensor(&raw mut w, l, cstr!("self_attn.k_proj.bias")),
                        count: kvdim as usize,
                    },
                    WeightPart {
                        tensor: layer_tensor(&raw mut w, l, cstr!("self_attn.v_proj.bias")),
                        count: kvdim as usize,
                    },
                ];
                let mut gu: [WeightPart; 2] = [
                    WeightPart {
                        tensor: layer_tensor(&raw mut w, l, cstr!("mlp.gate_proj.weight")),
                        count: I as usize * H as usize,
                    },
                    WeightPart {
                        tensor: layer_tensor(&raw mut w, l, cstr!("mlp.up_proj.weight")),
                        count: I as usize * H as usize,
                    },
                ];
                if !upload_tensor(
                    buf,
                    layer_tensor(&raw mut w, l, cstr!("input_layernorm.weight")),
                    H as usize,
                    &raw mut (*L).in_ln,
                    ptr::null_mut::<u64>(),
                ) || !upload_tensor(
                    buf,
                    layer_tensor(&raw mut w, l, cstr!("post_attention_layernorm.weight")),
                    H as usize,
                    &raw mut (*L).post_ln,
                    ptr::null_mut::<u64>(),
                ) || !upload_weight(
                    buf,
                    &raw mut qkv as *mut WeightPart,
                    3usize,
                    false,
                    &raw mut (*L).qkv_w,
                    if use_fp8 != 0 {
                        &raw mut (*L).qkv_sc
                    } else {
                        ptr::null_mut::<u64>()
                    },
                ) || !upload_weight(
                    buf,
                    &raw mut bias as *mut WeightPart,
                    3usize,
                    true,
                    &raw mut (*L).qkv_b,
                    ptr::null_mut::<u64>(),
                ) || !upload_tensor(
                    buf,
                    layer_tensor(&raw mut w, l, cstr!("self_attn.o_proj.weight")),
                    H as usize * H as usize,
                    &raw mut (*L).o_w,
                    if use_fp8 != 0 {
                        &raw mut (*L).o_sc
                    } else {
                        ptr::null_mut::<u64>()
                    },
                ) || !upload_weight(
                    buf,
                    &raw mut gu as *mut WeightPart,
                    2usize,
                    false,
                    &raw mut (*L).gu_w,
                    if use_fp8 != 0 {
                        &raw mut (*L).gu_sc
                    } else {
                        ptr::null_mut::<u64>()
                    },
                ) || !upload_tensor(
                    buf,
                    layer_tensor(&raw mut w, l, cstr!("mlp.down_proj.weight")),
                    H as usize * I as usize,
                    &raw mut (*L).down_w,
                    if use_fp8 != 0 {
                        &raw mut (*L).down_sc
                    } else {
                        ptr::null_mut::<u64>()
                    },
                ) {
                    break 'fail_load;
                }
                l += 1;
            }
        }
        // Reuse the staging buffer for RoPE tables up to 2048 positions.
        g_mod.max_rope = 2048;
        let half: i32 = Dh / 2;
        let table_bytes: usize =
            ((g_mod.max_rope as usize * half as usize) as u64 * size_of::<f32>() as u64) as usize;
        if table_bytes > (4u32 * 1024u32 * 1024u32 / 2u32) as usize {
            break 'fail_load;
        }
        let hcos: *mut f32 = buf.cast::<f32>();
        let hsin: *mut f32 = buf.wrapping_add(table_bytes).cast::<f32>();
        {
            let mut pos: i32 = 0;
            while pos < g_mod.max_rope {
                for i in 0..half {
                    let inv_freq: f64 =
                        1.0f64 / pow(g_mod.cfg.rope_theta as f64, (2 * i) as f64 / Dh as f64);
                    let ang: f64 = pos as f64 * inv_freq;
                    *hcos.wrapping_offset((pos * half + i) as isize) = cos(ang) as f32;
                    *hsin.wrapping_offset((pos * half + i) as isize) = sin(ang) as f32;
                }
                pos += 1;
            }
        }
        if (g_cu.cuMemAlloc).unwrap()(&raw mut g_mod.cos_tbl, table_bytes) != 0
            || (g_cu.cuMemAlloc).unwrap()(&raw mut g_mod.sin_tbl, table_bytes) != 0
            || (g_cu.cuMemcpyHtoD).unwrap()(g_mod.cos_tbl, hcos.cast::<c_void>(), table_bytes) != 0
            || (g_cu.cuMemcpyHtoD).unwrap()(g_mod.sin_tbl, hsin.cast::<c_void>(), table_bytes) != 0
        {
            break 'fail_load;
        }
        free(buf.cast::<c_void>());
        qwen_weights_close(&raw mut w);
        g_mod.loaded = true;
        fprintf!(
            error_stream(),
            cstr!("[KRAM Neural] Loaded %s (%dL H=%d %s) in %.2fs\n"),
            model_spec,
            g_mod.cfg.num_layers,
            g_mod.cfg.hidden_size,
            if use_fp8 != 0 {
                cstr!("FP8-E4M3")
            } else {
                cstr!("BF16")
            },
            kram_now_sec() - t0
        );
        return true;
    }
    free(buf.cast::<c_void>());
    qwen_weights_close(&raw mut w);
    unload_model(&raw mut g_mod);
    false
}

unsafe fn ensure_scratch(model: *mut GpuModel, batch: i32, max_seq: i32) -> bool {
    if batch <= 0 || max_seq <= 0 {
        return false;
    }
    if (*model).alloc_B >= batch && (*model).alloc_seq >= max_seq {
        return true;
    }
    free_scratch(model);
    let m = &mut *model;
    let b = batch as usize;
    let h = m.cfg.hidden_size as usize;
    let inner = m.cfg.intermediate_size as usize;
    let vocab = m.cfg.vocab_size as usize;
    let q = (m.cfg.num_q_heads * m.cfg.head_dim) as usize;
    let kv = (m.cfg.num_kv_heads * m.cfg.head_dim) as usize;
    let layers = m.cfg.num_layers as usize;

    // The stream finishes every layer before projecting the final logits.
    // Reuse the logits allocation as two alternating BF16 regions and one
    // quantization buffer. Each region starts on a CUDA allocation boundary.
    let aligned = |bytes: usize| (bytes + 255) & !255;
    let a = aligned(2 * b * (q + 2 * kv).max(2 * inner).max(h));
    let second = aligned(2 * b * q.max(h).max(inner));
    let fp8_bytes = if m.use_fp8 != 0 { b * h.max(inner) } else { 0 };
    let bytes = (2 * b * vocab).max(a + second + fp8_bytes);
    let reserve = |addr: &mut u64, count: usize| (g_cu.cuMemAlloc).unwrap()(addr, count) == 0;
    let mut ok = reserve(&mut m.d_x, b * h * 2)
        && reserve(&mut m.d_norm, b * h * 2)
        && reserve(&mut m.d_logits, bytes)
        && (m.use_fp8 == 0
            || (reserve(&mut m.d_act_amax_u32, size_of::<u32>())
                && reserve(&mut m.d_act_scale, size_of::<f32>())))
        && reserve(&mut m.d_step, size_of::<i32>())
        && reserve(&mut m.d_pos, size_of::<i32>())
        && reserve(&mut m.d_cur_toks, b * size_of::<u32>());

    let kv_bytes = b * kv * max_seq as usize * 2;
    m.d_k_cache = calloc(layers, size_of::<u64>()).cast();
    m.d_v_cache = calloc(layers, size_of::<u64>()).cast();
    ok &= !m.d_k_cache.is_null() && !m.d_v_cache.is_null();
    for i in 0..layers {
        if !ok {
            break;
        }
        ok = reserve(&mut *m.d_k_cache.add(i), kv_bytes)
            && reserve(&mut *m.d_v_cache.add(i), kv_bytes);
    }
    if !ok {
        free_scratch(model);
        return false;
    }
    m.d_qkv = m.d_logits;
    m.d_attn = m.d_logits;
    m.d_gu = m.d_logits;
    m.d_down = m.d_logits;
    m.d_q = m.d_logits + a as u64;
    m.d_o = m.d_q;
    m.d_act = m.d_q;
    if fp8_bytes != 0 {
        m.d_fp8_act = m.d_q + second as u64;
    }
    m.alloc_B = batch;
    m.alloc_seq = max_seq;
    true
}

// The driver reads each argument using the kernel's actual parameter width.
// On our little-endian targets a u64 cell holds either a CUdeviceptr or a
// 32-bit scalar in its low half. Float arguments are passed as raw bits.
unsafe fn enqueue(
    function: *mut c_void,
    grid: (i32, i32),
    block: (i32, i32),
    args: &mut [u64],
) -> bool {
    let mut params = [ptr::null_mut::<c_void>(); 17];
    if args.len() > params.len() {
        return false;
    }
    for (p, a) in params.iter_mut().zip(args) {
        *p = ptr::from_mut(a).cast();
    }
    (g_cu.cuLaunchKernel).unwrap()(
        function,
        grid.0 as u32,
        grid.1 as u32,
        1,
        block.0 as u32,
        block.1 as u32,
        1,
        0,
        g_cu.stream,
        params.as_mut_ptr(),
        ptr::null_mut(),
    ) == 0
}

macro_rules! launch {
    ($kernel:ident, $grid:expr, $block:expr, $($arg:expr),+ $(,)?) => {
        if !enqueue(g_cu.$kernel, $grid, $block, &mut [$($arg as u64),+]) {
            return false;
        }
    };
}

// The cached cuBLASLt plan uses no workspace and no split reduction.
unsafe fn gpu_linear_plan(
    pl: &LtPlan,
    op: *mut c_void,
    weights: u64,
    input: u64,
    output: u64,
) -> bool {
    let mut alpha = 1.0f32;
    let mut beta = 0.0f32;
    let mut algo = pl.algo;
    let data = if pl.is_fp8 != 0 {
        let total = pl.B * pl.K;
        let grid = (((total + 255) / 256).min(512), 1);
        launch!(fn_absmax_init, (1, 1), (1, 1), g_mod.d_act_amax_u32);
        launch!(
            fn_bf16_absmax,
            grid,
            (256, 1),
            input,
            total,
            g_mod.d_act_amax_u32
        );
        launch!(
            fn_bf16_to_fp8,
            grid,
            (256, 1),
            input,
            g_mod.d_fp8_act,
            total,
            g_mod.d_act_amax_u32,
            g_mod.d_act_scale
        );
        g_mod.d_fp8_act
    } else {
        input
    };
    let desc = if op.is_null() { pl.opDesc } else { op };
    (g_cu.cublasLtMatmul).unwrap()(
        g_cu.cublasLt,
        desc,
        ptr::from_mut(&mut alpha).cast(),
        weights as *mut c_void,
        pl.aDesc,
        data as *mut c_void,
        pl.bDesc,
        ptr::from_mut(&mut beta).cast(),
        output as *mut c_void,
        pl.cDesc,
        output as *mut c_void,
        pl.cDesc,
        &mut algo,
        ptr::null_mut(),
        0,
        g_cu.stream,
    ) == 0
}

// Enqueue one token step on the model's stream. A zero mode only fills the
// key and value caches from the common prefix.
unsafe fn launch_one_step(layout: Windows, buffers: &StepBuffers) -> bool {
    let B = layout.batch as i32;
    let max_seq = layout.max_seq();
    let top_k = layout.top_k as i32;
    let mode = buffers.mode;
    // The owning GPU job keeps the model and its plans immutable during
    // graph capture. Kernels update device buffers, never this host record.
    let m = &*ptr::addr_of!(g_mod);
    let h = m.cfg.hidden_size;
    let inner = m.cfg.intermediate_size;
    let hq = m.cfg.num_q_heads;
    let hkv = m.cfg.num_kv_heads;
    let dh = m.cfg.head_dim;
    let eps = m.cfg.rms_norm_eps.to_bits();
    let attn_scale = (1.0f32 / sqrtf(dh as f32)).to_bits();
    let layers = m.cfg.num_layers as usize;

    launch!(
        fn_embed,
        ((h + 255) / 256, B),
        (256, 1),
        m.embed_w,
        m.d_cur_toks,
        m.d_x,
        B,
        h
    );
    for l in 0..layers {
        let layer = &*m.layers.add(l);
        // The fused kernel rounds the residual to BF16 before normalization.
        // This keeps exactly the same reduction and rounding as two launches.
        if l == 0 {
            launch!(
                fn_rmsnorm,
                (B, 1),
                (256, 1),
                m.d_x,
                layer.in_ln,
                m.d_norm,
                B,
                h,
                eps
            );
        } else {
            launch!(
                fn_res_rmsnorm,
                (B, 1),
                (256, 1),
                m.d_x,
                m.d_down,
                layer.in_ln,
                m.d_norm,
                B,
                h,
                eps
            );
        }
        if !gpu_linear_plan(&m.plans[0], layer.op_qkv, layer.qkv_w, m.d_norm, m.d_qkv) {
            return false;
        }
        let keys = *m.d_k_cache.add(l);
        let values = *m.d_v_cache.add(l);
        launch!(
            fn_rope_kv,
            (hq + hkv, B),
            (dh / 2, 1),
            m.d_qkv,
            layer.qkv_b,
            m.cos_tbl,
            m.sin_tbl,
            m.d_q,
            keys,
            values,
            m.d_pos,
            B,
            hq,
            hkv,
            dh,
            max_seq
        );
        if mode == 0 && l + 1 == layers {
            break;
        }
        launch!(
            fn_gqa_flash,
            (hkv, B),
            (32, hq / hkv),
            m.d_q,
            keys,
            values,
            m.d_attn,
            m.d_pos,
            B,
            hq,
            hkv,
            dh,
            max_seq,
            attn_scale
        );
        if !gpu_linear_plan(&m.plans[1], layer.op_o, layer.o_w, m.d_attn, m.d_o) {
            return false;
        }
        launch!(
            fn_res_rmsnorm,
            (B, 1),
            (256, 1),
            m.d_x,
            m.d_o,
            layer.post_ln,
            m.d_norm,
            B,
            h,
            eps
        );
        if !gpu_linear_plan(&m.plans[2], layer.op_gu, layer.gu_w, m.d_norm, m.d_gu) {
            return false;
        }
        launch!(
            fn_swiglu,
            ((inner + 255) / 256, B),
            (256, 1),
            m.d_gu,
            m.d_act,
            B,
            inner
        );
        if !gpu_linear_plan(&m.plans[3], layer.op_down, layer.down_w, m.d_act, m.d_down) {
            return false;
        }
    }
    if mode != 0 {
        launch!(
            fn_res_rmsnorm,
            (B, 1),
            (256, 1),
            m.d_x,
            m.d_down,
            m.final_ln,
            m.d_norm,
            B,
            h,
            eps
        );
        // The language model head always uses BF16, including FP8 models.
        if !gpu_linear_plan(
            &m.plans[4],
            m.plans[4].opDesc,
            m.lm_head_w,
            m.d_norm,
            m.d_logits,
        ) {
            return false;
        }
    }
    launch!(
        fn_topk_step,
        (B, 1),
        (256, 1),
        m.d_logits,
        B,
        m.cfg.vocab_size,
        top_k,
        mode,
        m.d_step,
        m.d_pos,
        m.d_cur_toks,
        buffers.targets,
        buffers.frequencies,
        buffers.escapes,
        buffers.states,
        buffers.rans,
        buffers.cursors,
        buffers.tokens,
        buffers.escape_cursors,
        buffers.decoded
    );
    launch!(fn_inc_step_pos, (1, 1), (1, 1), m.d_step, m.d_pos);
    true
}

// Replay a single token graph, with direct submission for short windows.
unsafe fn run_steps_graphed(n_steps: i32, layout: Windows, buffers: &StepBuffers) -> bool {
    let mode = buffers.mode;
    let B = layout.batch as i32;
    let zero = 0u32;
    if (g_cu.cuMemcpyHtoD).unwrap()(g_mod.d_step, ptr::from_ref(&zero).cast_mut().cast(), 4) != 0 {
        return false;
    }
    if n_steps <= 0 {
        return true;
    }
    static mut printed_graph: bool = false;
    let can_capture = (g_cu.cuStreamBeginCapture, g_cu.cuGraphInstantiateWithFlags);
    if n_steps >= 4 && can_capture.0.is_some() && can_capture.1.is_some() {
        let mut graph: *mut c_void = ptr::null_mut::<c_void>();
        let mut gexec: *mut c_void = ptr::null_mut::<c_void>();
        let br: i32 = (g_cu.cuStreamBeginCapture).unwrap()(g_cu.stream, 0);
        if br == 0 {
            let ok: bool = launch_one_step(layout, buffers);
            let er: i32 = (g_cu.cuStreamEndCapture).unwrap()(g_cu.stream, &raw mut graph);
            let ir: i32 = if ok && er == 0 && !graph.is_null() {
                (g_cu.cuGraphInstantiateWithFlags).unwrap()(&raw mut gexec, graph, 0u64)
            } else {
                -1
            };
            if ir == 0 {
                (g_cu.cuGraphDestroy).unwrap()(graph);
                if !printed_graph && mode != 0 {
                    fprintf!(
                        error_stream(),
                        cstr!("[KRAM CUDA] CUDA Graph ON (B=%d steps=%d)\n"),
                        B,
                        n_steps
                    );
                    printed_graph = true;
                }
                for _ in 0..n_steps {
                    if (g_cu.cuGraphLaunch).unwrap()(gexec, g_cu.stream) != 0 {
                        (g_cu.cuGraphExecDestroy).unwrap()(gexec);
                        return false;
                    }
                }
                let sr: i32 = (g_cu.cuStreamSynchronize).unwrap()(g_cu.stream);
                (g_cu.cuGraphExecDestroy).unwrap()(gexec);
                if sr != 0 {
                    fprintf!(
                        error_stream(),
                        cstr!("[KRAM CUDA ERR] cuStreamSynchronize (graph mode=%d) returned %d\n"),
                        mode,
                        sr
                    );
                }
                return sr == 0;
            }
            if !printed_graph && mode != 0 {
                fprintf!(
                    error_stream(),
                    cstr!("[KRAM CUDA] CUDA Graph FALLBACK (br=%d ok=%d er=%d ir=%d)\n"),
                    br,
                    if ok as i32 != 0 { 1 } else { 0 },
                    er,
                    ir
                );
                printed_graph = true;
            }
            if !graph.is_null() {
                (g_cu.cuGraphDestroy).unwrap()(graph);
            }
        }
    }
    // Fallback direct loop
    for _ in 0..n_steps {
        if !launch_one_step(layout, buffers) {
            return false;
        }
    }
    let sr: i32 = (g_cu.cuStreamSynchronize).unwrap()(g_cu.stream);
    if sr != 0 {
        fprintf!(
            error_stream(),
            cstr!("[KRAM CUDA ERR] cuStreamSynchronize (direct mode=%d) returned %d\n"),
            mode,
            sr
        );
    }
    sr == 0
}

// A KRN6 stream is split into equal lanes. The last lane may end in
// padding, and the final window in each lane may be shorter than length.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Windows {
    batch: usize,
    length: usize,
    stride: usize,
    prefix: usize,
    top_k: usize,
}

impl Windows {
    fn for_tokens(count: usize, len: usize, max_batch: usize, top_k: usize) -> Self {
        let mut batch = count.div_ceil(len).min(max_batch);
        if batch >= 16 {
            batch = batch.next_multiple_of(16).min(max_batch);
        }
        let stride = count.div_ceil(batch);
        let length = len.min(stride);
        let prefix = if stride > length && length > WARM_PREFIX as usize {
            WARM_PREFIX as usize
        } else {
            0
        };
        Self {
            batch,
            length,
            stride,
            prefix,
            top_k,
        }
    }

    fn count(self) -> usize {
        self.stride.div_ceil(self.length)
    }
    fn max_seq(self) -> i32 {
        (self.prefix + self.length + 1) as i32
    }
    fn steps(self, start: usize) -> usize {
        self.length.min(self.stride - start)
    }
    fn valid_size(self) -> bool {
        self.count() * self.length * self.batch <= 128 * 1024 * 1024
    }

    unsafe fn prepare(self) -> Option<()> {
        let model = ptr::addr_of_mut!(g_mod);
        (ensure_scratch(model, self.batch as i32, self.max_seq())
            && ensure_lt_plans(model, self.batch as i32))
        .then_some(())
    }
}

// The caller holds the neural job lock and the CUDA context stays current
// until all the window's allocations and captured graphs have been dropped.
struct DeviceBuffer {
    address: u64,
    capacity: usize,
}

impl DeviceBuffer {
    unsafe fn allocate(bytes: usize) -> Option<Self> {
        let mut address = 0;
        let capacity = bytes.max(1);
        if (g_cu.cuMemAlloc?)(&mut address, capacity) != 0 || address == 0 {
            return None;
        }
        Some(Self { address, capacity })
    }

    unsafe fn upload<T>(&self, values: &[T]) -> Option<()> {
        let n = core::mem::size_of_val(values);
        if n > self.capacity {
            return None;
        }
        if n != 0 && (g_cu.cuMemcpyHtoD?)(self.address, values.as_ptr().cast_mut().cast(), n) != 0 {
            return None;
        }
        Some(())
    }

    unsafe fn download<T>(&self, values: &mut [T]) -> Option<()> {
        let n = core::mem::size_of_val(values);
        if n > self.capacity {
            return None;
        }
        if n != 0 && (g_cu.cuMemcpyDtoH?)(values.as_mut_ptr().cast(), self.address, n) != 0 {
            return None;
        }
        Some(())
    }
}
impl Drop for DeviceBuffer {
    fn drop(&mut self) {
        unsafe {
            if let Some(free) = g_cu.cuMemFree {
                free(self.address);
            }
        }
    }
}

#[derive(Default)]
struct StepBuffers {
    mode: i32,
    targets: u64,
    frequencies: u64,
    escapes: u64,
    states: u64,
    rans: u64,
    cursors: u64,
    tokens: u64,
    escape_cursors: u64,
    decoded: u64,
}

struct WindowInput {
    initial: Vec<u32>,
    transposed: Vec<u32>,
    device: DeviceBuffer,
}

impl WindowInput {
    unsafe fn new(layout: Windows) -> Option<Self> {
        let count = layout.batch * layout.length;
        Some(Self {
            initial: vec![0; layout.batch],
            transposed: vec![0; count],
            device: DeviceBuffer::allocate(count * 4)?,
        })
    }

    unsafe fn upload(
        &mut self,
        layout: Windows,
        ids: &[u32],
        start: usize,
        steps: usize,
    ) -> Option<()> {
        let target = &mut self.transposed[..steps * layout.batch];
        for (lane, row) in ids.chunks_exact(layout.stride).enumerate() {
            for (step, &id) in row[start..start + steps].iter().enumerate() {
                target[step * layout.batch + lane] = id;
            }
        }
        self.device.upload(target)
    }

    // At a window boundary, rebuild the KV cache from the previous
    // prefix. These tokens do not consume any archive bytes.
    unsafe fn begin(&mut self, layout: Windows, ids: &[u32], start: usize) -> Option<()> {
        let zero = 0u32;
        let put = g_cu.cuMemcpyHtoD?;
        if put(g_mod.d_pos, ptr::from_ref(&zero).cast_mut().cast(), 4) != 0 {
            return None;
        }
        let prefix = if start == 0 { 0 } else { layout.prefix };
        if prefix == 0 {
            self.initial.fill(g_mod.cfg.bos_token_id as u32);
        } else {
            for (slot, row) in self.initial.iter_mut().zip(ids.chunks_exact(layout.stride)) {
                *slot = row[start - prefix];
            }
        }
        if put(
            g_mod.d_cur_toks,
            self.initial.as_mut_ptr().cast(),
            self.initial.len() * 4,
        ) != 0
        {
            return None;
        }
        if prefix != 0 {
            self.upload(layout, ids, start - prefix + 1, prefix - 1)?;
            let warmup = StepBuffers {
                targets: self.device.address,
                ..Default::default()
            };
            if !run_steps_graphed((prefix - 1) as i32, layout, &warmup) {
                return None;
            }
        }
        Some(())
    }
}

#[derive(Default)]
struct NeuralStreams {
    rans: Vec<u8>,
    metadata: Vec<u8>,
    escapes: Vec<u32>,
}

impl NeuralStreams {
    fn encode_window(&mut self, values: &[u32], escapes: &[i32], batch: usize) {
        // rANS consumes steps backwards. Append directly and reverse just
        // the new lane, then record its state, byte length and escape count.
        for lane in 0..batch {
            let offset = self.rans.len();
            let mut state = 1u64 << 31;
            for step in values.chunks_exact(batch).rev() {
                let packed = step[lane];
                let cum = u64::from(packed & 65535);
                let freq = u64::from((packed >> 16) + 1);
                while state >= freq << 23 {
                    self.rans.push(state as u8);
                    state >>= 8;
                }
                state = ((state / freq) << 16) + state % freq + cum;
            }
            self.rans[offset..].reverse();
            self.metadata.extend_from_slice(&state.to_le_bytes());
            self.metadata.put_size(self.rans.len() - offset);
            let first = self.escapes.len();
            for step in escapes.chunks_exact(batch) {
                if step[lane] >= 0 {
                    self.escapes.push(step[lane] as u32);
                }
            }
            self.metadata.put_size(self.escapes.len() - first);
        }
    }

    unsafe fn encode(layout: Windows, ids: &[u32]) -> Option<Self> {
        let mut window = WindowInput::new(layout)?;
        let count = layout.batch * layout.length;
        let frequencies = DeviceBuffer::allocate(count * 4)?;
        let escapes = DeviceBuffer::allocate(count * 4)?;
        let mut h_freq = vec![0u32; count];
        let mut h_esc = vec![0i32; count];
        let buffers = StepBuffers {
            mode: 1,
            targets: window.device.address,
            frequencies: frequencies.address,
            escapes: escapes.address,
            ..Default::default()
        };
        let mut streams = Self {
            rans: Vec::with_capacity(ids.len() / 2 + 256),
            metadata: Vec::with_capacity(layout.count() * layout.batch * 12),
            escapes: Vec::new(),
        };
        for start in (0..layout.stride).step_by(layout.length) {
            let steps = layout.steps(start);
            window.begin(layout, ids, start)?;
            window.upload(layout, ids, start, steps)?;
            if !run_steps_graphed(steps as i32, layout, &buffers) {
                return None;
            }
            let live = steps * layout.batch;
            frequencies.download(&mut h_freq[..live])?;
            escapes.download(&mut h_esc[..live])?;
            streams.encode_window(&h_freq[..live], &h_esc[..live], layout.batch);
        }
        Some(streams)
    }

    unsafe fn finish(
        self,
        layout: Windows,
        model: &[u8],
        fp8: bool,
        raw: usize,
        tokens: usize,
    ) -> Option<Vec<u8>> {
        let Self {
            rans,
            mut metadata,
            escapes,
        } = self;
        let count = escapes.len();
        let mut packed = KramBuf::EMPTY;
        let ok = zstd_compress_buf(metadata.as_mut_ptr(), metadata.len(), 9, false, &mut packed);
        let metadata = packed.take_vec();
        if !ok {
            return None;
        }
        let mut planes = Vec::with_capacity(count * 3);
        for shift in [16, 8, 0] {
            planes.extend(escapes.iter().map(|&v| (v >> shift) as u8));
        }
        drop(escapes);
        let ok = planes.is_empty()
            || lzma2_compress_buf(planes.as_mut_ptr(), planes.len(), 6, &mut packed);
        let escaped = packed.take_vec();
        if !ok {
            return None;
        }
        drop(planes);
        let mut output =
            Vec::with_capacity(96 + model.len() + rans.len() + metadata.len() + escaped.len());
        output.extend_from_slice(b"KRN6");
        output.push(u8::from(fp8));
        output.extend_from_slice(&(model.len() as u16).to_le_bytes());
        output.extend_from_slice(model);
        for x in [
            raw,
            tokens,
            layout.batch,
            layout.length,
            layout.count(),
            layout.prefix,
        ] {
            output.put_size(x);
        }
        output.extend_from_slice(&(layout.top_k as u16).to_le_bytes());
        output.put_size(count);
        output.put_field(&rans);
        output.put_field(&metadata);
        output.put_field(&escaped);
        Some(output)
    }
}

struct NeuralPayload<'a> {
    model: &'a [u8],
    fp8: i32,
    raw_len: usize,
    tokens: usize,
    layout: Windows,
    n_esc: usize,
    rans: &'a [u8],
    metadata: &'a [u8],
    escapes: &'a [u8],
}

impl<'a> NeuralPayload<'a> {
    fn read(data: &'a [u8]) -> Option<Self> {
        let mut reader = Decoder::new(data);
        if reader.read(4)? != b"KRN6" {
            return None;
        }
        let fp8 = reader.byte()? & 1;
        let n = usize::from(reader.word()?);
        let model = reader.read(n)?;
        if model.is_empty() || model.len() >= 512 || model.contains(&0) {
            return None;
        }
        let raw_len = usize::try_from(reader.varint()?).ok()?;
        let tokens = usize::try_from(reader.varint()?).ok()?;
        let batch = usize::try_from(reader.varint()?).ok()?;
        let length = usize::try_from(reader.varint()?).ok()?;
        let windows = usize::try_from(reader.varint()?).ok()?;
        let prefix = usize::try_from(reader.varint()?).ok()?;
        let top_k = usize::from(reader.word()?);
        let n_esc = usize::try_from(reader.varint()?).ok()?;
        if !(1..=512 * 1024 * 1024).contains(&raw_len)
            || !(1..=raw_len).contains(&tokens)
            || !(1..=1024).contains(&batch)
            || !(1..=1024).contains(&length)
            || !(1..=512).contains(&top_k)
            || prefix >= length
            || (prefix != 0 && prefix != WARM_PREFIX as usize)
        {
            return None;
        }
        let stride = tokens.div_ceil(batch);
        let layout = Windows {
            batch,
            length,
            prefix,
            top_k,
            stride,
        };
        if layout.count() != windows || n_esc > stride * batch || !layout.valid_size() {
            return None;
        }
        let rans = reader.field()?;
        let metadata = reader.field()?;
        let escapes = reader.field()?;
        if reader.remaining() != 0 || rans.len() > u32::MAX as usize {
            return None;
        }
        Some(Self {
            model,
            fp8,
            raw_len,
            tokens,
            layout,
            n_esc,
            rans,
            metadata,
            escapes,
        })
    }

    unsafe fn expand(bytes: &[u8], codec: i32, limit: usize) -> Option<Vec<u8>> {
        let mut raw = KramBuf::EMPTY;
        let ok = backend_decompress_cpu(
            codec,
            bytes.as_ptr().cast_mut(),
            bytes.len(),
            &mut raw,
            limit,
        );
        let data = raw.take_vec();
        ok.then_some(data)
    }

    unsafe fn upload_escapes(&self) -> Option<DeviceBuffer> {
        let count = self.n_esc;
        let buffer = DeviceBuffer::allocate(count * 4)?;
        if count == 0 && self.escapes.is_empty() {
            return Some(buffer);
        }
        if self.escapes.is_empty() {
            return None;
        }
        let planes = Self::expand(self.escapes, CODEC_LZMA2, count * 3)?;
        if planes.len() != count * 3 {
            return None;
        }
        // The split fields are 24-bit token IDs. Transfer them in bounded
        // chunks to avoid holding two full escape lists in host memory.
        let mut tokens = Vec::<u32>::with_capacity(count.min(65536));
        for start in (0..count).step_by(65536) {
            let end = count.min(start + 65536);
            tokens.clear();
            for i in start..end {
                let token = (u32::from(planes[i]) << 16)
                    | (u32::from(planes[count + i]) << 8)
                    | u32::from(planes[2 * count + i]);
                if token >= g_mod.cfg.vocab_size as u32 {
                    return None;
                }
                tokens.push(token);
            }
            let addr = buffer.address + (start * 4) as u64;
            if (g_cu.cuMemcpyHtoD?)(addr, tokens.as_mut_ptr().cast(), tokens.len() * 4) != 0 {
                return None;
            }
        }
        Some(buffer)
    }

    unsafe fn decode(&self) -> Option<Vec<u32>> {
        let layout = self.layout;
        let batch = layout.batch;
        let metadata = Self::expand(self.metadata, CODEC_ZSTD, layout.count() * batch * 28)?;
        let mut reader = Decoder::new(&metadata);
        let rans = DeviceBuffer::allocate(self.rans.len())?;
        rans.upload(self.rans)?;
        let escapes = self.upload_escapes()?;
        let states = DeviceBuffer::allocate(batch * 8)?;
        // The first half holds read positions, the second holds exclusive
        // ends. Store the live step count once after the byte offsets.
        let cursors = DeviceBuffer::allocate((2 * batch + 1) * 4)?;
        let escape_cursors = DeviceBuffer::allocate(batch * 8)?;
        let mut window = WindowInput::new(layout)?;
        let mut h_state = vec![0u64; batch];
        let mut h_rpos = vec![0u32; 2 * batch + 1];
        let mut h_epos = vec![0u32; 2 * batch];
        // The warmup ends before the decoder starts. Both use the same
        // step-major storage, avoiding an extra pair of window buffers.
        let buffers = StepBuffers {
            mode: 2,
            states: states.address,
            rans: rans.address,
            cursors: cursors.address,
            tokens: escapes.address,
            escape_cursors: escape_cursors.address,
            decoded: window.device.address,
            ..Default::default()
        };
        let mut ids = Vec::new();
        ids.try_reserve_exact(batch * layout.stride).ok()?;
        ids.resize(batch * layout.stride, 0u32);
        let (mut bytes, mut escaped) = (0usize, 0usize);
        for start in (0..layout.stride).step_by(layout.length) {
            let steps = layout.steps(start);
            for lane in 0..batch {
                let state = u64::from_le_bytes(reader.read(8)?.try_into().ok()?);
                let n = usize::try_from(reader.varint()?).ok()?;
                let e = usize::try_from(reader.varint()?).ok()?;
                if !(1u64 << 31..1u64 << 39).contains(&state)
                    || n > self.rans.len() - bytes
                    || e > self.n_esc - escaped
                    || e > steps
                {
                    return None;
                }
                h_state[lane] = state;
                h_rpos[lane] = bytes as u32;
                h_epos[lane] = escaped as u32;
                bytes += n;
                escaped += e;
                h_rpos[lane + batch] = bytes as u32;
                h_epos[lane + batch] = escaped as u32;
            }
            h_rpos[2 * batch] = steps as u32;
            window.begin(layout, &ids, start)?;
            states.upload(&h_state)?;
            cursors.upload(&h_rpos)?;
            escape_cursors.upload(&h_epos)?;
            if !run_steps_graphed(steps as i32, layout, &buffers) {
                return None;
            }
            let decoded = &mut window.transposed[..steps * batch];
            window.device.download(decoded)?;
            for (lane, row) in ids.chunks_exact_mut(layout.stride).enumerate() {
                for (step, slot) in row[start..start + steps].iter_mut().enumerate() {
                    let token = decoded[step * batch + lane];
                    if token == u32::MAX {
                        return None;
                    }
                    *slot = token;
                }
            }
        }
        if reader.remaining() != 0 || bytes != self.rans.len() || escaped != self.n_esc {
            return None;
        }
        ids.truncate(self.tokens);
        Some(ids)
    }
}

unsafe fn neural_compress(
    raw: *mut u8,
    len: usize,
    opts: *mut KramNeuralOpts,
    out: *mut KramBuf,
) -> Option<()> {
    if len == 0 {
        return None;
    }
    let opts = opts.as_ref();
    let spec = opts
        .map(|o| o.model_spec)
        .filter(|&s| !s.is_null() && *s != 0)
        .unwrap_or(cstr!("Qwen/Qwen2.5-0.5B"));
    let model = core::ffi::CStr::from_ptr(spec).to_bytes();
    let length = opts.map(|o| o.chunk_len).filter(|&n| n > 0).unwrap_or(512) as usize;
    let batch = opts
        .map(|o| o.batch_size)
        .filter(|&n| n > 0)
        .map(|n| n as usize);
    let top_k = opts
        .map(|o| o.top_k)
        .filter(|n| (1..=512).contains(n))
        .unwrap_or(512) as usize;
    let fp8 = opts.map_or(1, |o| o.use_fp8);
    if length > 1024
        || batch.is_some_and(|b| b > 1024)
        || model.len() >= 512
        || !ensure_model_loaded(spec, fp8)
    {
        return None;
    }
    // Preserve the C encoder's batch sizes and floating-point scale groups.
    let layers = g_mod.cfg.num_layers;
    let auto = match (layers, length <= 512) {
        (..=24, true) => 768,
        (..=24, false) => 384,
        (..=28, true) => 512,
        (_, true) => 384,
        (_, false) => 256,
    };
    let max_batch = if layers >= 32 {
        batch.unwrap_or(auto).min(auto)
    } else {
        batch.unwrap_or(auto)
    };
    let t0 = kram_now_sec();
    let current = &*ptr::addr_of!(g_mod);
    let vocab = current.bpe.as_deref()?;
    let input = core::slice::from_raw_parts(raw, len);
    let mut ids = vocab.encode(input);
    let tokens = ids.len();
    if tokens == 0 || !vocab.matches(&ids, input) {
        fprintf!(
            error_stream(),
            cstr!("[KRAM BPE ERROR] roundtrip mismatch for %zu bytes\n"),
            len
        );
        return None;
    }
    let layout = Windows::for_tokens(tokens, length, max_batch, top_k);
    if !layout.valid_size() {
        return None;
    }
    layout.prepare()?;
    ids.resize(layout.batch * layout.stride, g_mod.cfg.bos_token_id as u32);
    let streams = NeuralStreams::encode(layout, &ids)?;
    drop(ids);
    let n_esc = streams.escapes.len();
    let packed = streams.finish(layout, model, fp8 != 0, len, tokens)?;
    if (*out).data.is_null() {
        *out = KramBuf::from_vec(packed);
    } else {
        (*out).append(&packed);
    }
    let dt = kram_now_sec() - t0;
    let mb = len as f64 / 1048576.0;
    fprintf!(
        error_stream(),
        cstr!("[KRAM Neural ENC] %.2f MB -> %.2f MB (%.2f%%, esc=%.2f%%) in %.2fs (%.2f MB/s)\n"),
        mb,
        (*out).len as f64 / 1048576.0,
        100.0 * (*out).len as f64 / len as f64,
        100.0 * n_esc as f64 / tokens as f64,
        dt,
        if dt > 0.0 { mb / dt } else { 0.0 }
    );
    Some(())
}

unsafe fn neural_decompress(comp: *mut u8, len: usize, out: *mut KramBuf) -> Option<()> {
    if len < 16 {
        return None;
    }
    let payload = NeuralPayload::read(core::slice::from_raw_parts(comp, len))?;
    let mut spec = [0u8; 512];
    spec[..payload.model.len()].copy_from_slice(payload.model);
    if !ensure_model_loaded(spec.as_mut_ptr().cast(), payload.fp8) {
        return None;
    }
    payload.layout.prepare()?;
    let t0 = kram_now_sec();
    let ids = payload.decode()?;
    let model = &*ptr::addr_of!(g_mod);
    let vocab = model.bpe.as_deref()?;
    let decoded = vocab.decode_into(&ids, &mut *out, payload.raw_len);
    let ok = decoded.is_ok() && (*out).len == payload.raw_len;
    if !ok {
        let bad_i = decoded.err().unwrap_or(ids.len());
        fprintf!(error_stream(), cstr!("[KRAM Neural DEC DIAG] bpe_ok=%d out_len=%zu exp=%llu bad_i=%zu bad_tid=%u vocab=%u\n"),
            i32::from(decoded.is_ok()),(*out).len,payload.raw_len as u64,bad_i,ids.get(bad_i).copied().unwrap_or(0),vocab.len() as u32);
    }
    let dt = kram_now_sec() - t0;
    let mb = payload.raw_len as f64 / 1048576.0;
    fprintf!(
        error_stream(),
        cstr!("[KRAM Neural DEC] %.2f MB decoded (%s) in %.2fs (%.2f MB/s)\n"),
        mb,
        if ok { cstr!("EXACT") } else { cstr!("FAIL") },
        dt,
        if dt > 0.0 { mb / dt } else { 0.0 }
    );
    ok.then_some(())
}

pub(crate) unsafe fn kram_neural_compress(
    raw: *mut u8,
    len: usize,
    opts: *mut KramNeuralOpts,
    out: *mut KramBuf,
) -> bool {
    lock_neural();
    let ok = neural_compress(raw, len, opts, out).is_some();
    unlock_neural();
    ok
}

pub(crate) unsafe fn kram_neural_decompress(comp: *mut u8, len: usize, out: *mut KramBuf) -> bool {
    lock_neural();
    let ok = neural_decompress(comp, len, out).is_some();
    unlock_neural();
    ok
}

pub(crate) unsafe fn kram_neural_shutdown() {
    lock_neural();
    if !g_cu.ok {
        unlock_neural();
        return;
    }
    #[cfg(windows)]
    _InterlockedExchange(&raw mut cuda_ready, 0);
    (g_cu.cuCtxSetCurrent).unwrap()(g_cu.ctx);
    unload_model(&raw mut g_mod);
    if !g_cu.r#mod.is_null() {
        (g_cu.cuModuleUnload).unwrap()(g_cu.r#mod);
    }
    if !g_cu.cublasLt.is_null() {
        (g_cu.cublasLtDestroy).unwrap()(g_cu.cublasLt);
    }
    if !g_cu.stream.is_null() {
        (g_cu.cuStreamDestroy).unwrap()(g_cu.stream);
    }
    if !g_cu.ctx.is_null() {
        (g_cu.cuCtxDestroy).unwrap()(g_cu.ctx);
    }
    memset(&raw mut g_cu as *mut c_void, 0, size_of::<CudaApi>());
    unlock_neural();
}

// Sizes, alignments and selected offsets from the x64 headers.
native_layout!(cublasLtMatmulAlgo, 64, 8, data = 0);
native_layout!(
    cublasLtMatmulHeuristicResult,
    96,
    8,
    algo = 0,
    workspaceSize = 64,
    state = 72,
    wavesCount = 76,
    reserved = 80
);

#[cfg(test)]
mod stream_tests {
    use super::*;

    #[test]
    fn padded_lanes_and_short_windows() {
        let w = Windows::for_tokens(8193, 512, 768, 512);
        assert_eq!(
            (w.batch, w.stride, w.length, w.count(), w.prefix),
            (32, 257, 257, 1, 0)
        );
        let w = Windows::for_tokens(2 * 512 * 3 + 1, 512, 3, 128);
        assert_eq!(
            (w.batch, w.stride, w.length, w.count(), w.prefix),
            (3, 1025, 512, 3, 32)
        );
        assert_eq!(w.steps(1024), 1);
        for length in [1, 31, 32, 33, 512, 1024] {
            for batch in [1, 3, 16, 17, 64, 768] {
                for count in [1, 15, 16, 17, 1023, 1024, 1025, 16385, 293841] {
                    let w = Windows::for_tokens(count, length, batch, 512);
                    let total = (0..w.stride)
                        .step_by(w.length)
                        .map(|i| w.steps(i))
                        .sum::<usize>();
                    assert_eq!(total, w.stride);
                    assert!((count..count + w.batch).contains(&(w.batch * w.stride)));
                    assert!(w.batch <= batch && w.prefix < w.length && w.length <= length);
                }
            }
        }
    }

    #[test]
    fn cpu_check_of_neural_stream_layout_and_lane_boundaries() {
        let layout = Windows::for_tokens(1223, 128, 7, 41);
        let mut state = NeuralStreams::default();
        let mut cases = Vec::new();
        for start in (0..layout.stride).step_by(layout.length) {
            let count = layout.batch * layout.steps(start);
            let mut codes = Vec::new();
            let mut escaped = Vec::new();
            for i in 0..count {
                let freq = [1u32, 2, 3, 7, 1000, 8192, 32768, 65535, 65536][i % 9];
                let cum = (i as u32 * 59) % (65537 - freq);
                codes.push(((freq - 1) << 16) | cum);
                escaped.push(if i % 9 == 1 { i as i32 * 37 } else { -1 });
            }
            state.encode_window(&codes, &escaped, layout.batch);
            cases.push((codes, escaped));
        }
        let original_escapes = state.escapes.clone();
        let data = unsafe { state.finish(layout, b"Example/model", true, 5000, 1223) }.unwrap();
        let stream = NeuralPayload::read(&data).unwrap();
        assert_eq!(stream.layout, layout);
        assert_eq!(stream.tokens, 1223);
        assert_eq!(stream.raw_len, 5000);
        assert_eq!(stream.model, b"Example/model");
        assert_eq!(stream.n_esc, original_escapes.len());
        let raw = unsafe {
            NeuralPayload::expand(
                stream.metadata,
                CODEC_ZSTD,
                layout.count() * layout.batch * 28,
            )
        }
        .unwrap();
        let planes =
            unsafe { NeuralPayload::expand(stream.escapes, CODEC_LZMA2, stream.n_esc * 3) }
                .unwrap();
        let mut meta = Decoder::new(&raw);
        let mut compressed = Decoder::new(stream.rans);
        let mut escapes = 0;
        for (codes, esc) in &cases {
            for lane in 0..layout.batch {
                let mut state = u64::from_le_bytes(meta.read(8).unwrap().try_into().unwrap());
                let len = meta.varint().unwrap() as usize;
                let escape_count = meta.varint().unwrap() as usize;
                let mut bytes = Decoder::new(compressed.read(len).unwrap());
                let first = escapes;
                for index in (lane..codes.len()).step_by(layout.batch) {
                    let slot = state & 65535;
                    let cum = u64::from(codes[index] & 65535);
                    let freq = u64::from(codes[index] >> 16) + 1;
                    assert!((cum..cum + freq).contains(&slot));
                    state = freq * (state >> 16) + (slot - cum);
                    while state < 1 << 31 {
                        state = (state << 8) | bytes.byte().unwrap() as u64;
                    }
                    if esc[index] >= 0 {
                        let token = (u32::from(planes[escapes]) << 16)
                            | (u32::from(planes[stream.n_esc + escapes]) << 8)
                            | u32::from(planes[2 * stream.n_esc + escapes]);
                        assert_eq!(token, esc[index] as u32);
                        assert_eq!(token, original_escapes[escapes]);
                        escapes += 1;
                    }
                }
                assert_eq!(escapes - first, escape_count);
                assert_eq!(bytes.remaining(), 0);
                assert_eq!(state, 1 << 31);
            }
        }
        assert_eq!(escapes, stream.n_esc);
        assert_eq!(compressed.remaining(), 0);
        assert_eq!(meta.remaining(), 0);
        for end in 0..data.len() {
            assert!(NeuralPayload::read(&data[..end]).is_none());
        }
        let mut extra = data;
        extra.push(0);
        assert!(NeuralPayload::read(&extra).is_none());
    }
}
