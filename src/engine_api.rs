// The Windows clients and the DLL share these C signatures. The engine owns
// listings and preview readers. Only a pointer and count cross for input lists.
engine_api! {
    fn arc_fmt_parse(name: *mut i8) -> i32;
    fn arc_fmt_from_ext(path: *mut i8) -> i32;
    fn kram_progress_set(callback: Option<unsafe extern "C" fn(f64, *mut i8, *mut c_void)>, context: *mut c_void);
    fn kram_arc_pack(input: *mut i8, output: *mut i8, format: i32, mode: i32,
        options: *mut KramNeuralOpts, stats: *mut KramPackStats, quiet: bool) -> bool;
    fn kram_pack_paths(paths: *const *mut i8, count: usize, output: *mut i8,
        format: i32, mode: i32, options: *mut KramNeuralOpts, stats: *mut KramPackStats, quiet: bool) -> bool;
    fn kram_arc_unpack(path: *mut i8, dir: *mut i8, stats: *mut KramUnpackStats, quiet: bool) -> bool;
    fn kram_arc_info(path: *mut i8) -> bool;
    fn kram_arc_convert(input: *mut i8, output: *mut i8, format: i32, mode: i32, options: *mut KramNeuralOpts) -> bool;
    fn kram_arc_list(path: *mut i8, listing: *mut KramArcListing) -> bool;
    fn kram_arc_listing_free(listing: *mut KramArcListing);
    fn kram_arc_extract_one(path: *mut i8, name: *mut i8, output: *mut KramBuf) -> bool;
    fn kram_reader_current(reader: *mut c_void, path: *mut i8) -> bool;
    fn kram_reader_close(reader: *mut *mut c_void);
    fn kram_reader_preview(reader: *mut *mut c_void, path: *mut i8, name: *mut i8,
        size: u64, checksum: u32, output: *mut KramBuf) -> bool;
    fn kram_neural_available() -> bool;
    fn kram_neural_shutdown();
    fn kram_run_bench(corpus: *mut i8, modes: *mut i8, model: *mut i8, fp8: i32, context: i32) -> i32;
}
