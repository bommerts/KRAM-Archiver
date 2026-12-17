use crate::*;

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct QwenCfg {
    pub(crate) hidden_size: i32,
    pub(crate) intermediate_size: i32,
    pub(crate) num_layers: i32,
    pub(crate) num_q_heads: i32,
    pub(crate) num_kv_heads: i32,
    pub(crate) head_dim: i32,
    pub(crate) vocab_size: i32,
    pub(crate) bos_token_id: i32,
    pub(crate) tie_word_embeddings: i32,
    pub(crate) rms_norm_eps: f32,
    pub(crate) rope_theta: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct StTensor {
    pub(crate) name: *mut i8,
    pub(crate) file: *mut _iobuf,
    pub(crate) data_off: i64,
    pub(crate) nbytes: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct QwenWeights {
    pub(crate) cfg: QwenCfg,
    pub(crate) snapshot_dir: [i8; 512],
    pub(crate) shards: *mut *mut _iobuf,
    pub(crate) n_shards: i32,
    pub(crate) tensors: *mut StTensor,
    pub(crate) n_tensors: usize,
}
