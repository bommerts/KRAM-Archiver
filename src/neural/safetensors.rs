use crate::*;

#[cfg(windows)]
// KRAM Qwen2.5 Config + Streaming Safetensors Loader
// Supports both single `model.safetensors` (0.5B, 1.5B) and sharded
// `model-00001-of-00002.safetensors` + `model.safetensors.index.json` (3B)!
unsafe fn path_exists_file(p: *mut i8) -> bool {
    let a: u32 = GetFileAttributesA(p);
    a != u32::MAX && a & 16u32 == 0
}

#[cfg(target_os = "linux")]
// KRAM Qwen2.5 Config + Streaming Safetensors Loader
// Supports both single `model.safetensors` (0.5B, 1.5B) and sharded
// `model-00001-of-00002.safetensors` + `model.safetensors.index.json` (3B)!
unsafe fn path_exists_file(p: *mut i8) -> bool {
    let mut st: stat = unsafe { core::mem::zeroed() };
    stat(p, &raw mut st) == 0 && st.st_mode & 61440u32 == 32768u32
}

pub(crate) unsafe fn qwen_resolve_snapshot(model_spec: *mut i8, out_dir: *mut i8) -> bool {
    if model_spec.is_null() || *model_spec == 0 {
        return false;
    }
    // 1. Direct directory containing config.json
    let mut test_cfg: [i8; 600] = [0; 600];
    snprintf!(
        &raw mut test_cfg as *mut i8,
        size_of::<[i8; 600]>(),
        cstr!("%s/config.json"),
        model_spec
    );
    if path_exists_file(test_cfg.as_mut_ptr()) {
        snprintf!(out_dir, 512usize, cstr!("%s"), model_spec);
        return true;
    }
    let home: *mut i8 = getenv(if cfg!(windows) {
        cstr!("USERPROFILE")
    } else {
        cstr!("HOME")
    });
    if home.is_null() || *home == 0 {
        return false;
    }
    let mut repo_dir: [i8; 256] = [0; 256];
    if snprintf!(
        &raw mut repo_dir as *mut i8,
        size_of::<[i8; 256]>(),
        cstr!("models--%s"),
        model_spec
    ) as usize
        >= size_of::<[i8; 256]>()
    {
        return false;
    }
    {
        let mut p: *mut i8 = repo_dir.as_mut_ptr();
        while *p != 0 {
            if *p as i32 == b'/' as i32 || *p as i32 == b'\\' as i32 {
                // Replace single '/' with "--"
                let tail_len: usize = strlen(p.wrapping_add(1));
                if p.offset_from(repo_dir.as_mut_ptr()) as usize + 2usize + tail_len
                    >= size_of::<[i8; 256]>()
                {
                    return false;
                }
                memmove(
                    p.wrapping_add(2).cast::<c_void>(),
                    p.wrapping_add(1).cast::<c_void>(),
                    tail_len + 1usize,
                );
                *p = b'-' as i32 as i8;
                *p.wrapping_add(1) = b'-' as i32 as i8;
                p = p.wrapping_add(1);
            }
            p = p.wrapping_add(1);
        }
    }
    let mut found: bool = false;
    #[cfg(windows)]
    {
        let mut snap_pat: [i8; 600] = [0; 600];
        snprintf!(
            &raw mut snap_pat as *mut i8,
            size_of::<[i8; 600]>(),
            cstr!("%s\\.cache\\huggingface\\hub\\%s\\snapshots\\*"),
            home,
            &raw mut repo_dir as *mut i8
        );
        let mut fd: _WIN32_FIND_DATAA = unsafe { core::mem::zeroed() };
        let h: *mut c_void = FindFirstFileA(snap_pat.as_mut_ptr(), &raw mut fd);
        if h == -1isize as *mut c_void {
            return false;
        }
        'cycle2: loop {
            'step2: {
                if fd.cFileName[0] as i32 == b'.' as i32 {
                    break 'step2;
                }
                if fd.dwFileAttributes & 16u32 != 0 {
                    snprintf!(
                        out_dir,
                        512usize,
                        cstr!("%s\\.cache\\huggingface\\hub\\%s\\snapshots\\%s"),
                        home,
                        &raw mut repo_dir as *mut i8,
                        &raw mut fd.cFileName as *mut i8
                    );
                    snprintf!(
                        &raw mut test_cfg as *mut i8,
                        size_of::<[i8; 600]>(),
                        cstr!("%s/config.json"),
                        out_dir
                    );
                    if path_exists_file(test_cfg.as_mut_ptr()) {
                        found = true;
                        break 'cycle2;
                    }
                }
            }
            if FindNextFileA(h, &raw mut fd) == 0 {
                break;
            }
        }
        FindClose(h);
    }
    #[cfg(target_os = "linux")]
    {
        let mut snap_root: [i8; 600] = [0; 600];
        snprintf!(
            &raw mut snap_root as *mut i8,
            size_of::<[i8; 600]>(),
            cstr!("%s/.cache/huggingface/hub/%s/snapshots"),
            home,
            &raw mut repo_dir as *mut i8
        );
        let d: *mut c_void = opendir(snap_root.as_mut_ptr());
        if d.is_null() {
            return false;
        }
        let mut ent: *mut dirent = ptr::null_mut::<dirent>();
        'cycle2: while !({
            ent = readdir(d);
            ent
        })
        .is_null()
        {
            if (*ent).d_name[0] as i32 == b'.' as i32 {
                continue 'cycle2;
            }
            snprintf!(
                out_dir,
                512usize,
                cstr!("%s/%s"),
                &raw mut snap_root as *mut i8,
                &raw mut (*ent).d_name as *mut i8
            );
            snprintf!(
                &raw mut test_cfg as *mut i8,
                size_of::<[i8; 600]>(),
                cstr!("%s/config.json"),
                out_dir
            );
            if path_exists_file(test_cfg.as_mut_ptr()) {
                found = true;
                break 'cycle2;
            }
        }
        closedir(d);
    }

    found
}

unsafe fn json_find_double(s: *mut i8, key: *mut i8, out: *mut f64) -> bool {
    let mut pat: [i8; 128] = [0; 128];
    snprintf!(
        &raw mut pat as *mut i8,
        size_of::<[i8; 128]>(),
        cstr!("\"%s\""),
        key
    );
    let mut p: *mut i8 = strstr(s, pat.as_mut_ptr());
    if p.is_null() {
        return false;
    }
    p = p.wrapping_add(strlen(pat.as_mut_ptr()));
    while *p != 0 && *p as i32 != b':' as i32 {
        p = p.wrapping_add(1);
    }
    if *p as i32 != b':' as i32 {
        return false;
    }
    p = p.wrapping_add(1);
    while *p as i32 == b' ' as i32 || *p as i32 == 9 || *p as i32 == 13 || *p as i32 == 10 {
        p = p.wrapping_add(1);
    }
    if strncmp(p, cstr!("true"), 4usize) == 0 {
        *out = 1.0f64;
        return true;
    }
    if strncmp(p, cstr!("false"), 5usize) == 0 {
        *out = 0.0f64;
        return true;
    }
    let mut end: *mut i8 = ptr::null_mut::<i8>();
    let v: f64 = strtod(p, &raw mut end);
    if end == p || !(0.0f64..=2147483647.0f64).contains(&v) {
        return false;
    }
    *out = v;
    true
}

// Only metadata is kept in RAM. Check the byte ranges against the shard
// once, before any GPU memory is allocated.
unsafe fn parse_shard_header(
    j: *mut i8,
    jlen: usize,
    file: *mut _iobuf,
    payload: u64,
    w: *mut QwenWeights,
) -> bool {
    let mut p: usize = 0;
    while p < jlen && *j.wrapping_add(p) as i32 != b'{' as i32 {
        p += 1usize;
    }
    if p < jlen {
        p += 1usize;
    }
    let mut cap: usize = (*w).n_tensors + 512usize;
    let mut tensors: *mut StTensor = realloc(
        (*w).tensors as *mut c_void,
        (cap as u64 * size_of::<StTensor>() as u64) as usize,
    )
    .cast::<StTensor>();
    if tensors.is_null() {
        return false;
    }
    (*w).tensors = tensors;
    'cycle2: while p < jlen {
        while p < jlen
            && (*j.wrapping_add(p) as i32 == b' ' as i32
                || *j.wrapping_add(p) as i32 == 9
                || *j.wrapping_add(p) as i32 == 13
                || *j.wrapping_add(p) as i32 == 10
                || *j.wrapping_add(p) as i32 == b',' as i32)
        {
            p += 1usize;
        }
        if p >= jlen || *j.wrapping_add(p) as i32 == b'}' as i32 {
            break 'cycle2;
        }
        if *j.wrapping_add(p) as i32 != b'"' as i32 {
            p += 1usize;
            continue 'cycle2;
        }
        p += 1usize;
        let ks: usize = p;
        while p < jlen && *j.wrapping_add(p) as i32 != b'"' as i32 {
            p += 1usize;
        }
        let klen: usize = p - ks;
        if p < jlen {
            p += 1usize;
        }
        while p < jlen && *j.wrapping_add(p) as i32 != b'{' as i32 {
            p += 1usize;
        }
        if p >= jlen {
            break 'cycle2;
        }
        let os: usize = p;
        let mut depth: i32 = 0;
        'cycle6: while p < jlen {
            if *j.wrapping_add(p) as i32 == b'{' as i32 {
                depth += 1;
            } else if *j.wrapping_add(p) as i32 == b'}' as i32
                && ({
                    depth -= 1;
                    depth
                }) == 0
            {
                p += 1usize;
                break 'cycle6;
            }
            p += 1usize;
        }
        let olen: usize = p - os;
        if klen == 12usize
            && memcmp(
                j.wrapping_add(ks).cast::<c_void>(),
                cstr!("__metadata__") as *mut c_void,
                12usize,
            ) == 0
        {
            continue 'cycle2;
        }
        // Copy object substring temporarily for simple parsing
        let mut obj: [i8; 512] = [0; 512];
        let cpy: usize = (if olen < size_of::<[i8; 512]>() - 1usize {
            olen as u64
        } else {
            (size_of::<[i8; 512]>() - 1usize) as u64
        }) as usize;
        memcpy(
            obj.as_mut_ptr() as *mut c_void,
            j.wrapping_add(os).cast::<c_void>(),
            cpy,
        );
        *(obj.as_mut_ptr()).wrapping_add(cpy) = 0i8;
        let mut op: *mut i8 = strstr(obj.as_mut_ptr(), cstr!("\"data_offsets\""));
        if op.is_null()
            || ({
                op = strchr(op, b'[' as i32);
                op
            })
            .is_null()
        {
            return false;
        }
        let mut end: *mut i8 = ptr::null_mut::<i8>();
        let o0: u64 = strtoull(
            {
                let slot = &raw mut op;
                let prev = *slot;
                *slot = prev.wrapping_add(1);
                *slot
            },
            &raw mut end,
            10,
        );
        if end == op {
            return false;
        }
        op = end.wrapping_add(strspn(end, cstr!(" \r\n\t")));
        if *({
            let before = op;
            op = op.wrapping_add(1);
            before
        }) as i32
            != b',' as i32
        {
            return false;
        }
        let o1: u64 = strtoull(op, &raw mut end, 10);
        if end == op
            || *end.wrapping_add(strspn(end, cstr!(" \r\n\t"))) as i32 != b']' as i32
            || o0 > o1
            || o1 > payload
        {
            return false;
        }
        if (*w).n_tensors >= cap {
            cap *= 2usize;
            tensors = realloc(
                (*w).tensors as *mut c_void,
                (cap as u64 * size_of::<StTensor>() as u64) as usize,
            )
            .cast::<StTensor>();
            if tensors.is_null() {
                return false;
            }
            (*w).tensors = tensors;
        }
        let t: *mut StTensor = (*w).tensors.wrapping_add((*w).n_tensors);
        (*t).name = malloc(klen + 1usize).cast::<i8>();
        if (*t).name.is_null() {
            return false;
        }
        memcpy(
            (*t).name as *mut c_void,
            j.wrapping_add(ks).cast::<c_void>(),
            klen,
        );
        *(*t).name.wrapping_add(klen) = 0i8;
        (*t).file = file;
        (*t).data_off = ((8usize + jlen) as u64 + o0) as i64;
        (*t).nbytes = o1 - o0;
        (*w).n_tensors += 1usize;
    }
    true
}

unsafe fn open_shard(path: *mut i8, w: *mut QwenWeights, index: i32) -> bool {
    let file: *mut _iobuf = {
        let slot = (*w).shards.wrapping_offset(index as isize);
        *slot = kram_open_read(path);
        *slot
    };
    if file.is_null() || _fseeki64(file, 0i64, 2) != 0 {
        return false;
    }
    let size: i64 = _ftelli64(file);
    let mut prefix: [u8; 8] = [0; 8];
    if size < 16i64
        || _fseeki64(file, 0i64, 0) != 0
        || fread(
            prefix.as_mut_ptr() as *mut c_void,
            1usize,
            size_of::<[u8; 8]>(),
            file,
        ) != size_of::<[u8; 8]>()
    {
        return false;
    }
    let len: u64 = rd_u64le(prefix.as_mut_ptr());
    if len == 0 || len > (8u32 * 1024u32 * 1024u32) as u64 || len > size as u64 - 8u64 {
        return false;
    }
    let header: *mut i8 = malloc(len as usize).cast::<i8>();
    if header.is_null() {
        return false;
    }
    let ok: bool = fread(header.cast::<c_void>(), 1usize, len as usize, file) == len as usize
        && parse_shard_header(header, len as usize, file, size as u64 - 8u64 - len, w);
    free(header.cast::<c_void>());
    ok
}

pub(crate) unsafe fn qwen_weights_open(snapshot_dir: *mut i8, w: *mut QwenWeights) -> bool {
    memset(w.cast::<c_void>(), 0, size_of::<QwenWeights>());
    snprintf!(
        &raw mut (*w).snapshot_dir as *mut i8,
        size_of::<[i8; 512]>(),
        cstr!("%s"),
        snapshot_dir
    );
    // 1. Load config.json
    let mut cfg_path: [i8; 600] = [0; 600];
    snprintf!(
        &raw mut cfg_path as *mut i8,
        size_of::<[i8; 600]>(),
        cstr!("%s/config.json"),
        snapshot_dir
    );
    let mut cb: KramBuf = unsafe { core::mem::zeroed() };
    buf_init(&raw mut cb);
    if !kram_read_file(cfg_path.as_mut_ptr(), &raw mut cb) {
        buf_free(&raw mut cb);
        return false;
    }
    buf_push(&raw mut cb, 0u8);
    let cs: *mut i8 = cb.data.cast::<i8>();
    let mut v: f64 = 0.0;
    if json_find_double(cs, cstr!("hidden_size"), &raw mut v) {
        (*w).cfg.hidden_size = v as i32;
    }
    if json_find_double(cs, cstr!("intermediate_size"), &raw mut v) {
        (*w).cfg.intermediate_size = v as i32;
    }
    if json_find_double(cs, cstr!("num_hidden_layers"), &raw mut v) {
        (*w).cfg.num_layers = v as i32;
    }
    if json_find_double(cs, cstr!("num_attention_heads"), &raw mut v) {
        (*w).cfg.num_q_heads = v as i32;
    }
    if json_find_double(cs, cstr!("num_key_value_heads"), &raw mut v) {
        (*w).cfg.num_kv_heads = v as i32;
    }
    if json_find_double(cs, cstr!("vocab_size"), &raw mut v) {
        (*w).cfg.vocab_size = v as i32;
    }
    if json_find_double(cs, cstr!("bos_token_id"), &raw mut v) {
        (*w).cfg.bos_token_id = v as i32;
    } else {
        (*w).cfg.bos_token_id = 151643;
    }
    if json_find_double(cs, cstr!("tie_word_embeddings"), &raw mut v) {
        (*w).cfg.tie_word_embeddings = if v > 0.5f64 { 1 } else { 0 };
    } else {
        (*w).cfg.tie_word_embeddings = 1;
    }
    if json_find_double(cs, cstr!("rms_norm_eps"), &raw mut v) {
        (*w).cfg.rms_norm_eps = v as f32;
    } else {
        (*w).cfg.rms_norm_eps = 1E-6_f32;
    }
    if json_find_double(cs, cstr!("rope_theta"), &raw mut v) {
        (*w).cfg.rope_theta = v as f32;
    } else {
        (*w).cfg.rope_theta = 1.0E+6f32;
    }
    buf_free(&raw mut cb);
    if (*w).cfg.hidden_size <= 0
        || (*w).cfg.hidden_size > 2147483647 / 3
        || (*w).cfg.intermediate_size <= 0
        || (*w).cfg.intermediate_size > 2147483647 / 2
        || (*w).cfg.vocab_size <= 0
        || (*w).cfg.num_layers <= 0
        || (*w).cfg.num_q_heads <= 0
        || (*w).cfg.num_kv_heads <= 0
        || (*w).cfg.num_q_heads % (*w).cfg.num_kv_heads != 0
        || (*w).cfg.hidden_size % (*w).cfg.num_q_heads != 0
    {
        return false;
    }
    (*w).cfg.head_dim = (*w).cfg.hidden_size / (*w).cfg.num_q_heads;
    if (*w).cfg.head_dim > 128 || (*w).cfg.head_dim % 32 != 0 {
        return false;
    }
    // 2. Open single `model.safetensors` OR enumerate all `model-*.safetensors` shards
    let mut single_path: [i8; 600] = [0; 600];
    snprintf!(
        &raw mut single_path as *mut i8,
        size_of::<[i8; 600]>(),
        cstr!("%s/model.safetensors"),
        snapshot_dir
    );
    if path_exists_file(single_path.as_mut_ptr()) {
        (*w).shards = calloc(1usize, size_of::<*mut _iobuf>()).cast::<*mut _iobuf>();
        if (*w).shards.is_null() {
            return false;
        }
        (*w).n_shards = 1;
        if !open_shard(single_path.as_mut_ptr(), w, 0) {
            qwen_weights_close(w);
            return false;
        }
        return true;
    }
    // Sharded model: scan `model-*.safetensors`
    let mut shard_paths: [[i8; 600]; 32] = [[0; 600]; 32];
    let mut ns: i32 = 0;
    #[cfg(windows)]
    {
        let mut pat: [i8; 600] = [0; 600];
        snprintf!(
            &raw mut pat as *mut i8,
            size_of::<[i8; 600]>(),
            cstr!("%s\\model-*.safetensors"),
            snapshot_dir
        );
        let mut fd: _WIN32_FIND_DATAA = unsafe { core::mem::zeroed() };
        let h: *mut c_void = FindFirstFileA(pat.as_mut_ptr(), &raw mut fd);
        if h == -1isize as *mut c_void {
            return false;
        }
        loop {
            if ns < 32 && fd.dwFileAttributes & 16u32 == 0 {
                snprintf!(
                    (&raw mut shard_paths as *mut [i8; 600]).wrapping_offset(
                        ({
                            let before = ns;
                            ns += 1;
                            before
                        }) as isize
                    ) as *mut i8,
                    600usize,
                    cstr!("%s/%s"),
                    snapshot_dir,
                    &raw mut fd.cFileName as *mut i8
                );
            }
            if FindNextFileA(h, &raw mut fd) == 0 {
                break;
            }
        }
        FindClose(h);
    }
    #[cfg(target_os = "linux")]
    {
        let d: *mut c_void = opendir(snapshot_dir);
        if d.is_null() {
            return false;
        }
        let mut ent: *mut dirent = ptr::null_mut::<dirent>();
        while !({
            ent = readdir(d);
            ent
        })
        .is_null()
        {
            let nl: usize = strlen(&raw mut (*ent).d_name as *mut i8);
            if ns < 32
                && nl > 18usize
                && strncmp(&raw mut (*ent).d_name as *mut i8, cstr!("model-"), 6usize) == 0
                && strcmp(
                    (&raw mut (*ent).d_name as *mut i8)
                        .wrapping_add(nl)
                        .wrapping_sub(12),
                    cstr!(".safetensors"),
                ) == 0
            {
                snprintf!(
                    (&raw mut shard_paths as *mut [i8; 600]).wrapping_offset(
                        ({
                            let before = ns;
                            ns += 1;
                            before
                        }) as isize
                    ) as *mut i8,
                    600usize,
                    cstr!("%s/%s"),
                    snapshot_dir,
                    &raw mut (*ent).d_name as *mut i8
                );
            }
        }
        closedir(d);
    }
    if ns == 0 {
        return false;
    }
    (*w).shards = calloc(ns as usize, size_of::<*mut _iobuf>()).cast::<*mut _iobuf>();
    if (*w).shards.is_null() {
        return false;
    }
    (*w).n_shards = ns;
    {
        let mut i: i32 = 0;
        while i < ns {
            if !open_shard(
                (&raw mut shard_paths as *mut [i8; 600]).wrapping_offset(i as isize) as *mut i8,
                w,
                i,
            ) {
                qwen_weights_close(w);
                return false;
            }
            i += 1;
        }
    }
    true
}

pub(crate) unsafe fn qwen_weights_close(w: *mut QwenWeights) {
    if w.is_null() {
        return;
    }
    {
        let mut i: usize = 0;
        while i < (*w).n_tensors {
            free((*(*w).tensors.wrapping_add(i)).name as *mut c_void);
            i += 1usize;
        }
    }
    free((*w).tensors as *mut c_void);
    {
        let mut i: i32 = 0;
        while i < (*w).n_shards {
            if !(*(*w).shards.wrapping_offset(i as isize)).is_null() {
                fclose(*(*w).shards.wrapping_offset(i as isize));
            }
            i += 1;
        }
    }
    free((*w).shards as *mut c_void);
    memset(w.cast::<c_void>(), 0, size_of::<QwenWeights>());
}

pub(crate) unsafe fn qwen_tensor(w: *mut QwenWeights, name: *mut i8) -> *mut StTensor {
    {
        let mut i: usize = 0;
        while i < (*w).n_tensors {
            if strcmp((*(*w).tensors.wrapping_add(i)).name, name) == 0 {
                return (*w).tensors.wrapping_add(i);
            }
            i += 1usize;
        }
    }
    ptr::null_mut::<StTensor>()
}
