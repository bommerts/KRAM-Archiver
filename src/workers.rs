//! Bounded CPU workers for parallel loops and ordered archive output.
//!
//! The caller owns the jobs, input buffers and callback context. All native
//! worker handles are joined before any of that storage leaves scope.
use crate::*;
use alloc::vec::Vec;
use core::{
    cell::UnsafeCell,
    ptr::null_mut,
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
};

const MAX_THREADS: usize = 32;
// Threads that only wait for a file server. One wait covers up to 64 handles.
const MAX_READERS: usize = 64;
const MAX_SLOTS: usize = 1024;

#[cfg(windows)]
type Handle = *mut c_void;
#[cfg(target_os = "linux")]
type Handle = u64;
#[cfg(windows)]
type ThreadResult = u32;
#[cfg(target_os = "linux")]
type ThreadResult = *mut c_void;
type EntryPoint = unsafe extern "C" fn(*mut c_void) -> ThreadResult;

struct Threads {
    handles: [Handle; MAX_READERS],
    count: usize,
}

impl Threads {
    /// The caller keeps arg alive and stationary until this group is dropped.
    unsafe fn start(n: usize, entry: EntryPoint, arg: *mut c_void) -> Self {
        let mut group = Self {
            handles: core::mem::zeroed(),
            count: 0,
        };
        for _ in 0..n.min(MAX_READERS) {
            let handle = &mut group.handles[group.count];
            #[cfg(windows)]
            {
                *handle = CreateThread(null_mut(), 0, Some(entry), arg, 0, null_mut());
                if !handle.is_null() {
                    group.count += 1;
                }
            }
            #[cfg(target_os = "linux")]
            if pthread_create(handle, null_mut(), Some(entry), arg) == 0 {
                group.count += 1;
            }
        }
        group
    }
}

impl Drop for Threads {
    fn drop(&mut self) {
        if self.count == 0 {
            return;
        }
        // A failed join would leave a worker with dangling pointers into
        // the caller's stack. Never release those objects while it can run.
        unsafe {
            #[cfg(windows)]
            {
                let status = WaitForMultipleObjects(
                    self.count as u32,
                    self.handles.as_mut_ptr(),
                    1,
                    u32::MAX,
                );
                for &h in &self.handles[..self.count] {
                    if status != 0 && WaitForSingleObject(h, u32::MAX) != 0 {
                        abort();
                    }
                    CloseHandle(h);
                }
            }
            #[cfg(target_os = "linux")]
            for &thread in &self.handles[..self.count] {
                if pthread_join(thread, null_mut()) != 0 {
                    abort();
                }
            }
        }
    }
}

type TaskFn = unsafe extern "C" fn(usize, *mut c_void);
struct Job {
    spread: bool,
    next: AtomicUsize,
    count: usize,
    task: TaskFn,
    context: *mut c_void,
}

unsafe extern "C" fn run_job(arg: *mut c_void) -> ThreadResult {
    let job = &*arg.cast::<Job>();
    loop {
        // Only the index must be unique. Joining publishes the results.
        let i = job.next.fetch_add(1, Relaxed);
        if i >= job.count {
            break;
        }
        let index = if job.spread {
            spread_index(i, job.count)
        } else {
            i
        };
        (job.task)(index, job.context);
    }
    core::mem::zeroed()
}

pub(crate) unsafe fn kram_parallel_for(
    count: usize,
    max_threads: i32,
    task: Option<TaskFn>,
    context: *mut c_void,
) {
    if let Some(task) = task {
        parallel_entries(count, max_threads, false, task, context);
    }
}

// Each folder and each small file on a share takes a few answers from the
// server. Asking for many at once keeps the line busy, and a thread that only
// waits needs no CPU of its own.
pub(crate) unsafe fn kram_parallel_read(
    remote: bool,
    count: usize,
    max_threads: i32,
    task: TaskFn,
    context: *mut c_void,
) {
    if remote {
        run_entries(count, count.min(MAX_READERS), false, task, context);
    } else {
        parallel_entries(count, max_threads, false, task, context);
    }
}

// Start the largest jobs first, even if several would land in the
// same lane. Only the work list changes, preserving archive order.
pub(crate) fn heavy_first<T>(jobs: &mut [T], workers: usize, cost: impl Fn(&T) -> usize) {
    if workers <= 1 || workers >= jobs.len() {
        return;
    }
    let smallest = |jobs: &[T]| (0..workers).min_by_key(|&i| cost(&jobs[i])).unwrap();
    let mut lane = smallest(jobs);
    for i in workers..jobs.len() {
        if cost(&jobs[i]) > cost(&jobs[lane]) {
            jobs.swap(i, lane);
            lane = smallest(jobs);
        }
    }
}

// Nearby entries tend to share a parent folder. Take turns across 32
// contiguous slices of the list to avoid making every writer wait for
// the same directory. Give the first few slices one extra item each.
#[inline]
pub(crate) fn spread_index(i: usize, count: usize) -> usize {
    const LANES: usize = 32;
    let lane = i % LANES;
    lane * (count / LANES) + lane.min(count % LANES) + i / LANES
}

// Only independent extraction jobs may be reordered. Each callback uses
// the original index for both its input and its private result slot.
pub(crate) unsafe fn parallel_entries(
    count: usize,
    max_threads: i32,
    spread: bool,
    task: TaskFn,
    context: *mut c_void,
) {
    if count == 0 {
        return;
    }
    let limit = count.min(max_threads.clamp(1, MAX_THREADS as i32) as usize);
    let workers = if limit == 1 {
        1
    } else {
        limit.min(kram_cpu_count().max(1) as usize)
    };
    run_entries(count, workers, spread, task, context);
}

unsafe fn run_entries(
    count: usize,
    workers: usize,
    spread: bool,
    task: TaskFn,
    context: *mut c_void,
) {
    if workers <= 1 {
        for i in 0..count {
            task(i, context);
        }
        return;
    }
    let job = Job {
        spread: spread && count >= 64,
        next: AtomicUsize::new(0),
        count,
        task,
        context,
    };
    let arg = (&raw const job).cast_mut().cast::<c_void>();
    let threads = Threads::start(workers - 1, run_job, arg);
    // The caller consumes any unclaimed work even if no thread started.
    run_job(arg);
    drop(threads);
}

pub(crate) unsafe fn kram_format_budget(cap_mib: u32) -> u64 {
    u64::from(kram_work_mib(cap_mib)) << 20
}

#[cfg(windows)]
type Mutex = _RTL_CRITICAL_SECTION;
#[cfg(windows)]
type Condition = _RTL_CONDITION_VARIABLE;
#[cfg(target_os = "linux")]
type Mutex = pthread_mutex_t;
#[cfg(target_os = "linux")]
type Condition = pthread_cond_t;

pub(crate) struct Gate<T = Queue> {
    mutex: UnsafeCell<Mutex>,
    space: UnsafeCell<Condition>,
    ready: UnsafeCell<Condition>,
    turn: UnsafeCell<Condition>,
    state: UnsafeCell<T>,
}

#[derive(Clone, Copy)]
enum Event {
    Space,
    Ready,
    Turn,
}

impl<T> Gate<T> {
    pub(crate) fn new(state: T) -> Self {
        unsafe {
            Self {
                mutex: UnsafeCell::new(core::mem::zeroed()),
                space: UnsafeCell::new(core::mem::zeroed()),
                ready: UnsafeCell::new(core::mem::zeroed()),
                turn: UnsafeCell::new(core::mem::zeroed()),
                state: UnsafeCell::new(state),
            }
        }
    }

    // Initialize in place, after the pipeline has reached its final address.
    pub(crate) unsafe fn initialize(&self) -> bool {
        #[cfg(windows)]
        {
            InitializeCriticalSection(self.mutex.get());
            InitializeConditionVariable(self.space.get());
            InitializeConditionVariable(self.ready.get());
            InitializeConditionVariable(self.turn.get());
        }
        #[cfg(target_os = "linux")]
        {
            if pthread_mutex_init(self.mutex.get(), null_mut()) != 0 {
                return false;
            }
            if pthread_cond_init(self.space.get(), null_mut()) != 0 {
                pthread_mutex_destroy(self.mutex.get());
                return false;
            }
            if pthread_cond_init(self.ready.get(), null_mut()) != 0 {
                pthread_cond_destroy(self.space.get());
                pthread_mutex_destroy(self.mutex.get());
                return false;
            }
            if pthread_cond_init(self.turn.get(), null_mut()) != 0 {
                pthread_cond_destroy(self.ready.get());
                pthread_cond_destroy(self.space.get());
                pthread_mutex_destroy(self.mutex.get());
                return false;
            }
        }
        true
    }

    pub(crate) unsafe fn destroy(&self) {
        #[cfg(windows)]
        DeleteCriticalSection(self.mutex.get());
        #[cfg(target_os = "linux")]
        {
            pthread_cond_destroy(self.turn.get());
            pthread_cond_destroy(self.ready.get());
            pthread_cond_destroy(self.space.get());
            pthread_mutex_destroy(self.mutex.get());
        }
    }

    pub(crate) fn lock(&self) -> Locked<'_, T> {
        unsafe {
            #[cfg(windows)]
            EnterCriticalSection(self.mutex.get());
            #[cfg(target_os = "linux")]
            if pthread_mutex_lock(self.mutex.get()) != 0 {
                abort();
            }
        }
        Locked(self)
    }

    fn condition(&self, event: Event) -> *mut Condition {
        match event {
            Event::Space => self.space.get(),
            Event::Ready => self.ready.get(),
            Event::Turn => self.turn.get(),
        }
    }
}

// Waiting needs an exclusive borrow of the guard. Rust therefore cannot
// keep a borrow of the queue across a wait that releases the lock.
pub(crate) struct Locked<'a, T>(&'a Gate<T>);

impl<T> Locked<'_, T> {
    pub(crate) fn queue(&mut self) -> &mut T {
        unsafe { &mut *self.0.state.get() }
    }

    fn wait(&mut self, event: Event) {
        let condition = self.0.condition(event);
        unsafe {
            #[cfg(windows)]
            if SleepConditionVariableCS(condition, self.0.mutex.get(), u32::MAX) == 0 {
                abort();
            }
            #[cfg(target_os = "linux")]
            if pthread_cond_wait(condition, self.0.mutex.get()) != 0 {
                abort();
            }
        }
    }

    fn wake(&self, event: Event) {
        let condition = self.0.condition(event);
        unsafe {
            #[cfg(windows)]
            WakeAllConditionVariable(condition);
            #[cfg(target_os = "linux")]
            pthread_cond_broadcast(condition);
        }
    }

    // For something that only one of the waiting threads can use.
    fn wake_one(&self, event: Event) {
        let condition = self.0.condition(event);
        unsafe {
            #[cfg(windows)]
            WakeConditionVariable(condition);
            #[cfg(target_os = "linux")]
            pthread_cond_signal(condition);
        }
    }
}

impl<T> Drop for Locked<'_, T> {
    fn drop(&mut self) {
        unsafe {
            #[cfg(windows)]
            LeaveCriticalSection(self.0.mutex.get());
            #[cfg(target_os = "linux")]
            pthread_mutex_unlock(self.0.mutex.get());
        }
    }
}

// Decode in parallel but extend a single file sequentially. Skipping
// ahead can force the filesystem to zero-fill large unwritten ranges.
pub(crate) struct OrderedWriter {
    file: *mut _iobuf,
    position: Gate<Option<usize>>,
}

impl OrderedWriter {
    pub(crate) unsafe fn run(file: *mut _iobuf, work: impl FnOnce(&Self)) -> bool {
        let writer = Self {
            file,
            position: Gate::new(Some(0)),
        };
        if !file.is_null() && !writer.position.initialize() {
            return false;
        }
        work(&writer);
        if !file.is_null() {
            writer.position.destroy();
        }
        true
    }

    pub(crate) fn cancel(&self) {
        if !self.file.is_null() {
            let mut guard = self.position.lock();
            *guard.queue() = None;
            guard.wake(Event::Ready);
        }
    }

    pub(crate) unsafe fn write(&self, at: usize, bytes: &[u8]) -> bool {
        if self.file.is_null() {
            return true;
        }
        let mut guard = self.position.lock();
        while let Some(next) = *guard.queue() {
            if at == next {
                if fwrite(bytes.as_ptr().cast_mut().cast(), 1, bytes.len(), self.file)
                    != bytes.len()
                {
                    return false;
                }
                *guard.queue() = Some(at + bytes.len());
                guard.wake(Event::Ready);
                return true;
            }
            guard.wait(Event::Ready);
        }
        false
    }
}

type Read = unsafe extern "C" fn(usize, *mut c_void, *mut c_void) -> bool;
type Produce = unsafe extern "C" fn(usize, *mut c_void, *mut u64, *mut c_void) -> bool;
type Emit = unsafe extern "C" fn(usize, *mut c_void, *mut c_void) -> bool;
type Cleanup = unsafe extern "C" fn(*mut c_void);

pub(crate) struct Queue {
    next: usize,
    emitted: usize,
    bytes: u64,
    producing: usize,
    failed: bool,
    ready: Vec<bool>,
    retained: Vec<u64>,
}

struct Pipeline<'a> {
    gate: Gate,
    costs: &'a [u64],
    first: Vec<usize>,
    budget: u64,
    slots: *mut u8,
    stride: usize,
    capacity: usize,
    producers: usize,
    remote: bool,
    read: Read,
    produce: Produce,
    cleanup: Cleanup,
    context: *mut c_void,
}

// A large file near the end of a folder can outlast every other worker.
// Promote only jobs inside the first ring of output slots. Leave room for
// their growing output buffers and the next entry needed by the writer.
// After these jobs the unclaimed entries stay in their original order.
fn first_jobs(costs: &[u64], workers: usize, budget: u64) -> Vec<usize> {
    let mut space = budget / 3;
    let mut order: Vec<_> = (0..costs.len())
        .take_while(|&i| costs[i] <= space)
        .collect();
    if order.len() <= workers || workers < 2 {
        return Vec::new();
    }
    for start in 0..workers {
        let mut best = start;
        for i in start + 1..order.len() {
            if costs[order[i]] > costs[order[best]] {
                best = i;
            }
        }
        let cost = costs[order[best]];
        if cost > space {
            break;
        }
        space -= cost;
        order[start..=best].rotate_right(1);
    }
    order
}

impl Pipeline<'_> {
    fn claim(&self) -> Option<usize> {
        let mut guard = self.gate.lock();
        loop {
            let q = guard.queue();
            if q.failed || q.next == self.costs.len() {
                return None;
            }
            let index = self.first.get(q.next).copied().unwrap_or(q.next);
            let cost = self.costs[index];
            let pending = q.next - q.emitted;
            // A single entry larger than the budget may proceed alone.
            if pending == 0
                || (pending < self.capacity
                    && q.bytes <= self.budget
                    && cost <= self.budget - q.bytes)
            {
                q.next += 1;
                q.bytes += cost;
                return Some(index);
            }
            guard.wait(Event::Space);
        }
    }

    // On a share more threads read than may compress. What they have read
    // stays charged to the budget while they wait here for their turn.
    fn wait_turn(&self) -> bool {
        let mut guard = self.gate.lock();
        loop {
            let q = guard.queue();
            if q.failed {
                return false;
            }
            if q.producing < self.producers {
                q.producing += 1;
                return true;
            }
            guard.wait(Event::Turn);
        }
    }

    unsafe fn slot(&self, id: usize) -> *mut c_void {
        self.slots.add(id * self.stride).cast()
    }

    unsafe fn clear(&self, id: usize) {
        (self.cleanup)(self.slot(id));
    }

    unsafe fn work(&self) {
        while let Some(index) = self.claim() {
            let id = index % self.capacity;
            let slot = self.slot(id);
            ptr::write_bytes(slot.cast::<u8>(), 0, self.stride);
            let mut held = 0;
            let turn = (self.read)(index, slot, self.context) && (!self.remote || self.wait_turn());
            let ok = turn && (self.produce)(index, slot, &mut held, self.context);
            if !ok {
                self.clear(id);
            }
            let mut guard = self.gate.lock();
            let q = guard.queue();
            if turn && self.remote {
                q.producing -= 1;
            }
            q.bytes -= self.costs[index];
            q.ready[id] = ok;
            if ok {
                q.retained[id] = held;
                q.bytes += held;
            } else {
                q.failed = true;
            }
            let notify = !ok || index == q.emitted;
            guard.wake(Event::Space);
            if notify {
                guard.wake(Event::Ready);
            }
            if !ok {
                guard.wake(Event::Turn);
                break;
            }
            if self.remote {
                guard.wake_one(Event::Turn);
            }
        }
    }

    unsafe fn write_all(&self, emit: Emit) -> bool {
        for index in 0..self.costs.len() {
            let id = index % self.capacity;
            let mut guard = self.gate.lock();
            loop {
                let q = guard.queue();
                if q.failed {
                    return false;
                }
                if q.ready[id] {
                    break;
                }
                guard.wait(Event::Ready);
            }
            drop(guard);
            // This slot cannot be reclaimed until emitted advances.
            let ok = emit(index, self.slot(id), self.context);
            self.clear(id);
            let mut guard = self.gate.lock();
            let q = guard.queue();
            q.ready[id] = false;
            q.bytes -= q.retained[id];
            q.emitted += 1;
            if !ok {
                q.failed = true;
            }
            guard.wake(Event::Space);
            if !ok {
                guard.wake(Event::Turn);
                return false;
            }
        }
        true
    }
}

unsafe extern "C" fn run_pipeline(arg: *mut c_void) -> ThreadResult {
    (*arg.cast::<Pipeline>()).work();
    core::mem::zeroed()
}

// Each format supplies the four operations for one output slot. Both the
// normal path and the early-error path must release any retained buffers.
// Only reading may wait for a file server. All the rest needs a CPU.
pub(crate) struct SlotOps {
    pub(crate) remote: bool,
    pub(crate) read: Read,
    pub(crate) produce: Produce,
    pub(crate) emit: Emit,
    pub(crate) cleanup: Cleanup,
}

pub(crate) unsafe fn kram_ordered_pipeline(
    count: usize,
    total_units: u64,
    stride: usize,
    costs: *mut u64,
    budget: u64,
    ops: SlotOps,
    context: *mut c_void,
) -> bool {
    if count == 0 {
        return true;
    }
    let SlotOps {
        remote,
        read,
        produce,
        emit,
        cleanup,
    } = ops;
    if stride == 0 || costs.is_null() {
        return false;
    }
    // One unit per input byte plus 4 KiB per file for setup. Limiting
    // concurrent dictionaries on smaller archives avoids holding a full
    // set of workers while the writer waits on a few early entries.
    let target = (total_units / (3 << 20)).clamp(12, MAX_THREADS as u64) as usize;
    let producers = count.min(target).min(kram_cpu_count().max(1) as usize);
    let workers = if remote {
        count.min(MAX_READERS)
    } else {
        producers
    };
    let capacity = if workers == 1 {
        1
    } else {
        count.min(MAX_SLOTS)
    };
    let mut ready = Vec::new();
    let mut retained = Vec::new();
    if ready.try_reserve_exact(capacity).is_err() || retained.try_reserve_exact(capacity).is_err() {
        return false;
    }
    ready.resize(capacity, false);
    retained.resize(capacity, 0);
    let slots = calloc(capacity, stride).cast::<u8>();
    if slots.is_null() {
        return false;
    }
    let queue = Queue {
        next: 0,
        emitted: 0,
        bytes: 0,
        producing: 0,
        failed: false,
        ready,
        retained,
    };
    let costs = core::slice::from_raw_parts(costs, count);
    let mut pipeline = Pipeline {
        gate: Gate::new(queue),
        costs,
        first: first_jobs(&costs[..capacity], workers, budget),
        budget,
        slots,
        stride,
        capacity,
        producers,
        remote,
        read,
        produce,
        cleanup,
        context,
    };
    let mut ok = true;
    let mut inline = true;
    if workers > 1 && pipeline.gate.initialize() {
        let arg = (&raw const pipeline).cast_mut().cast();
        let threads = Threads::start(workers, run_pipeline, arg);
        inline = threads.count == 0;
        if !inline {
            ok = pipeline.write_all(emit);
        }
        drop(threads);
        pipeline.gate.destroy();
        for (id, &ready) in pipeline.gate.state.get_mut().ready.iter().enumerate() {
            if ready {
                cleanup(slots.add(id * stride).cast());
            }
        }
    }
    if inline {
        // No worker claimed a slot if initialization or all starts failed.
        for index in 0..count {
            ptr::write_bytes(slots, 0, stride);
            let mut held = 0;
            ok = read(index, slots.cast(), context)
                && produce(index, slots.cast(), &mut held, context)
                && emit(index, slots.cast(), context);
            pipeline.clear(0);
            if !ok {
                break;
            }
        }
    }
    free(slots.cast());
    ok
}

// Give each callback a distinct element, keeping the array and any borrowed
// inputs alive until all the native workers have joined.
pub(crate) fn parallel_items<T: Send, F: Fn(usize, &mut T) + Sync>(
    items: &mut [T],
    limit: i32,
    f: F,
) {
    struct Work<T, F> {
        first: *mut T,
        apply: F,
    }
    unsafe extern "C" fn apply<T, F: Fn(usize, &mut T)>(i: usize, arg: *mut c_void) {
        let work = &*arg.cast::<Work<T, F>>();
        (work.apply)(i, &mut *work.first.add(i));
    }
    let mut job = Work {
        first: items.as_mut_ptr(),
        apply: f,
    };
    // The queue visits each index exactly once. It never returns before
    // callbacks finish, even if the system could only start some threads.
    unsafe {
        kram_parallel_for(
            items.len(),
            limit,
            Some(apply::<T, F>),
            (&raw mut job).cast(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::sync::atomic::{AtomicBool, Ordering::SeqCst};

    const JOBS: usize = 300;
    #[derive(Default)]
    struct Seen {
        want_reading: usize,
        reading: AtomicUsize,
        most_reading: AtomicUsize,
        producing: AtomicUsize,
        most_producing: AtomicUsize,
        kept: AtomicUsize,
        emitted: AtomicUsize,
        fail_at: Option<usize>,
        failed: AtomicBool,
        reads_after_failure: AtomicUsize,
    }

    unsafe extern "C" fn read(i: usize, slot: *mut c_void, arg: *mut c_void) -> bool {
        let seen = &*arg.cast::<Seen>();
        if seen.failed.load(SeqCst) {
            seen.reads_after_failure.fetch_add(1, SeqCst);
        }
        let now = seen.reading.fetch_add(1, SeqCst) + 1;
        seen.most_reading.fetch_max(now, SeqCst);
        // Like a server that answers only once enough requests are waiting.
        let start = std::time::Instant::now();
        while seen.most_reading.load(SeqCst) < seen.want_reading && start.elapsed().as_secs() < 5 {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        seen.reading.fetch_sub(1, SeqCst);
        if seen.fail_at == Some(i) {
            seen.failed.store(true, SeqCst);
            return false;
        }
        seen.kept.fetch_add(1, SeqCst);
        *slot.cast::<usize>() = i + 1;
        true
    }

    unsafe extern "C" fn produce(
        i: usize,
        slot: *mut c_void,
        held: *mut u64,
        arg: *mut c_void,
    ) -> bool {
        let seen = &*arg.cast::<Seen>();
        assert_eq!(*slot.cast::<usize>(), i + 1);
        let now = seen.producing.fetch_add(1, SeqCst) + 1;
        seen.most_producing.fetch_max(now, SeqCst);
        std::thread::sleep(std::time::Duration::from_millis(1));
        seen.producing.fetch_sub(1, SeqCst);
        *held = 1;
        true
    }

    unsafe extern "C" fn emit(i: usize, slot: *mut c_void, arg: *mut c_void) -> bool {
        let seen = &*arg.cast::<Seen>();
        assert_eq!(*slot.cast::<usize>(), i + 1);
        seen.emitted.fetch_add(1, SeqCst) == i
    }

    // The pipeline has no context here, so a slot keeps a count of its own.
    static CLEARED: AtomicUsize = AtomicUsize::new(0);
    unsafe extern "C" fn cleanup(slot: *mut c_void) {
        CLEARED.fetch_add(usize::from(*slot.cast::<usize>() != 0), SeqCst);
        *slot.cast::<usize>() = 0;
    }

    fn run(remote: bool, want_reading: usize, fail_at: Option<usize>, budget: u64) -> (bool, Seen) {
        let mut seen = Seen {
            want_reading,
            fail_at,
            ..Seen::default()
        };
        let mut costs = [10u64; JOBS];
        CLEARED.store(0, SeqCst);
        let ok = unsafe {
            kram_ordered_pipeline(
                JOBS,
                0,
                size_of::<usize>(),
                costs.as_mut_ptr(),
                budget,
                SlotOps {
                    remote,
                    read,
                    produce,
                    emit,
                    cleanup,
                },
                (&raw mut seen).cast(),
            )
        };
        assert_eq!(CLEARED.load(SeqCst), seen.kept.load(SeqCst));
        (ok, seen)
    }

    #[test]
    fn a_share_gets_more_readers_but_no_more_producers() {
        let cpus = unsafe { kram_cpu_count() } as usize;
        let (ok, local) = run(false, 0, None, 1 << 20);
        assert!(ok && local.emitted.load(SeqCst) == JOBS);
        assert!(local.most_reading.load(SeqCst) <= cpus.min(12));
        let (ok, share) = run(true, 40, None, 1 << 20);
        assert!(ok && share.emitted.load(SeqCst) == JOBS);
        assert!(share.most_reading.load(SeqCst) >= 40);
        assert!(share.most_producing.load(SeqCst) <= cpus.min(12));
        // Everything that is read or waits for its turn counts as memory.
        let (ok, tight) = run(true, 5, None, 50);
        assert!(ok && tight.emitted.load(SeqCst) == JOBS);
        assert!(tight.most_reading.load(SeqCst) <= 5);
        // Requests already on their way may finish. No new ones are made.
        let (ok, lost) = run(true, 40, Some(70), 1 << 20);
        assert!(!ok);
        assert!(lost.reads_after_failure.load(SeqCst) <= MAX_READERS);
    }

    #[test]
    fn pipeline_promotes_only_jobs_that_fit_before_a_large_entry() {
        let costs = [3, 4, 2, 8, 6, 5, 1, 25, 11];
        assert_eq!(first_jobs(&costs, 3, 45), [3, 4, 0, 1, 2, 5, 6]);
        assert!(first_jobs(&costs, 3, 8).is_empty());
        assert!(first_jobs(&costs, 1, 99).is_empty());
    }

    #[test]
    fn first_jobs_are_largest_without_dropping_entries() {
        let mut entries = [1, 5, 4, 7, 1, 9, 2, 8, 3, 6];
        let original = entries;
        heavy_first(&mut entries, 1, |x| *x);
        assert_eq!(entries, original);
        heavy_first(&mut entries, 3, |x| *x);
        assert_eq!(&entries[..3], &[7, 8, 9]);
        entries.sort_unstable();
        assert_eq!(entries, [1, 1, 2, 3, 4, 5, 6, 7, 8, 9]);
        let mut same_lane = [1, 2, 9, 3, 8, 4, 7, 5];
        heavy_first(&mut same_lane, 2, |x| *x);
        same_lane[..2].sort_unstable();
        assert_eq!(same_lane[..2], [8, 9]);
    }

    #[test]
    fn interleaved_queue_visits_every_entry_once() {
        for count in (1..=129).chain([175, 340, 556, 1023, 1024, 4096, 499999, 500000]) {
            let mut seen = alloc::vec![false;count];
            for i in 0..count {
                let slot = &mut seen[spread_index(i, count)];
                assert!(!*slot);
                *slot = true;
            }
            assert!(seen.iter().all(|&set| set));
        }
    }
}
