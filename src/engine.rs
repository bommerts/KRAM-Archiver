extern crate alloc;
mod heap;
mod workers;
use workers::*;
const VERSION: *mut i8 = concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr() as *mut i8;
include!("runtime.rs");
mod types;
use types::*;
mod util;
use util::*;
mod detector;
use detector::*;
mod dedup;
use dedup::*;
mod format;
use format::*;
mod rans;
use rans::*;
mod backend;
use backend::*;
mod archive;
use archive::*;
#[path = "transforms/transforms.rs"]
mod transforms;
use transforms::*;
#[path = "transforms/tx_deflate.rs"]
mod tx_deflate;
use tx_deflate::*;
#[path = "transforms/tx_delta.rs"]
mod tx_delta;
use tx_delta::*;
#[path = "transforms/tx_jpeg.rs"]
mod tx_jpeg;
use tx_jpeg::*;
#[path = "transforms/tx_pe_x64.rs"]
mod tx_pe_x64;
use tx_pe_x64::*;
#[path = "transforms/tx_png_bmp.rs"]
mod tx_png_bmp;
use tx_png_bmp::*;
#[path = "transforms/tx_tabular.rs"]
mod tx_tabular;
use tx_tabular::*;
#[path = "transforms/tx_wav_float.rs"]
mod tx_wav_float;
use tx_wav_float::*;
#[path = "transforms/tx_xml.rs"]
mod tx_xml;
use tx_xml::*;
#[path = "formats/fmt_common.rs"]
mod fmt_common;
use fmt_common::*;
#[cfg_attr(windows, path = "formats/scratch.rs")]
#[cfg_attr(target_os = "linux", path = "formats/scratch_linux.rs")]
mod scratch;
use scratch::*;
#[path = "formats/fmt_zip.rs"]
mod fmt_zip;
use fmt_zip::*;
#[path = "formats/fmt_zip_big.rs"]
mod fmt_zip_big;
use fmt_zip_big::*;
#[path = "formats/fmt_rar.rs"]
mod fmt_rar;
use fmt_rar::*;
#[path = "formats/fmt_arj.rs"]
mod fmt_arj;
use fmt_arj::*;
#[path = "formats/fmt_iso.rs"]
mod fmt_iso;
use fmt_iso::*;
mod preview;
use preview::*;
#[path = "neural/neural_internal.rs"]
mod neural_internal;
use neural_internal::*;
#[path = "neural/bpe.rs"]
mod bpe;
use bpe::*;
#[path = "neural/cuda_neural.rs"]
mod cuda_neural;
use cuda_neural::*;
#[path = "neural/safetensors.rs"]
mod safetensors;
use safetensors::*;
