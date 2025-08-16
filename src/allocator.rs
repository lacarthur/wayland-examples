use std::{
    collections::HashMap,
    ffi::c_void,
    fmt::Debug,
    os::fd::{AsFd, OwnedFd},
    ptr::null_mut,
    slice::from_raw_parts_mut,
};

use rustix::{
    fs::{Mode, ftruncate},
    mm::{MapFlags, MremapFlags, ProtFlags, mmap, mremap},
    shm,
};
use wayland_client::{
    Dispatch, Proxy, QueueHandle,
    backend::ObjectId,
    protocol::{
        wl_buffer,
        wl_shm::{self, Format},
        wl_shm_pool,
    },
};

use crate::BufferInfo;

use log::debug;

const SHM_PATH: &str = "/wayland_example_shm";
const MIN_POOL_SIZE: usize = 300 * 800;

pub struct Allocator {
    proxy: wl_shm_pool::WlShmPool,
    size: usize,
    file_descriptor: OwnedFd,
    address: *mut c_void,

    available_buffer: Option<(wl_buffer::WlBuffer, BufferInfo)>,

    /// to a buffer id, this hashmap associates the offset of the beginning of the buffer, and its
    /// size
    allocated_buffers: HashMap<ObjectId, (usize, BufferInfo)>,

    /// the blocks are stored as (offset, size) and ordered by offset.
    blocks: Vec<(usize, usize)>,
}

impl Debug for Allocator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Allocator")
            .field("size", &self.size)
            .field("blocks", &self.blocks)
            .finish()
    }
}

impl Drop for Allocator {
    fn drop(&mut self) {
        shm::unlink(SHM_PATH).unwrap();
    }
}

impl Allocator {
    pub fn new<State: Dispatch<wl_shm_pool::WlShmPool, ()> + 'static>(
        size: usize,
        shm: wl_shm::WlShm,
        qh: &QueueHandle<State>,
    ) -> Allocator {
        let fd = shm::open(
            SHM_PATH,
            shm::OFlags::CREATE | shm::OFlags::EXCL | shm::OFlags::RDWR,
            Mode::RUSR | Mode::WUSR,
        )
        .unwrap();

        // if we tried allocating a shared memory object with size zero, for instance, mmap would
        // give an error
        let size = std::cmp::max(size, MIN_POOL_SIZE);

        ftruncate(&fd, size as u64).unwrap();

        let ptr = unsafe {
            mmap(
                null_mut(),
                size,
                ProtFlags::READ | ProtFlags::WRITE,
                MapFlags::SHARED,
                &fd,
                0,
            )
            .unwrap()
        };

        let pool = shm.create_pool(fd.as_fd(), size as i32, qh, ());

        Allocator {
            proxy: pool,
            size,
            file_descriptor: fd,
            address: ptr,
            available_buffer: None,
            allocated_buffers: HashMap::new(),
            blocks: Vec::new(),
        }
    }

    fn resize(&mut self, new_size: usize) {
        debug!("Resizing allocator: new_size: {new_size}");
        debug!("Current look: {self:?}");
        if new_size <= self.size {
            return;
        }

        ftruncate(self.file_descriptor.as_fd(), new_size as u64).unwrap();
        unsafe {
            let new_address =
                mremap(self.address, self.size, new_size, MremapFlags::MAYMOVE).unwrap();
            self.address = new_address;
        }
        self.size = new_size;
        self.proxy.resize(new_size as i32);
        debug!("New look: {self:?}");
    }

    pub fn allocate_buffer<State: Dispatch<wl_buffer::WlBuffer, ()> + 'static>(
        &mut self,
        info: BufferInfo,
        qh: &QueueHandle<State>,
    ) -> wl_buffer::WlBuffer {
        debug!("allocating buffer with info {info:?}");
        debug!("allocator state: {self:?}");

        match self.available_buffer.take() {
            Some((buffer, old_info)) if old_info == info => {
                debug!("Reusing previously freed buffer");
                return buffer;
            }
            Some((buffer, _)) => self.free_buffer(&buffer.id()),
            None => (),
        }

        let BufferInfo { height, width } = info;
        let stride = width * 4;
        let buffer_size = height * stride;

        let mut end_past_block = 0;
        for (index, (beginning_address, block_size)) in self.blocks.iter().enumerate() {
            let free_size = beginning_address - end_past_block;
            if free_size >= buffer_size {
                let offset = end_past_block;
                let buffer = self.proxy.create_buffer(
                    offset as i32,
                    width as i32,
                    height as i32,
                    stride as i32,
                    Format::Xrgb8888,
                    qh,
                    (),
                );
                self.allocated_buffers.insert(buffer.id(), (offset, info));
                self.blocks.insert(index, (offset, buffer_size));
                return buffer;
            }

            end_past_block = beginning_address + block_size;
        }

        let free_size = self.size - end_past_block;

        if free_size < buffer_size {
            let new_required_size = end_past_block + buffer_size;
            self.resize(new_required_size);
        }
        let offset = end_past_block;
        let buffer = self.proxy.create_buffer(
            offset as i32,
            width as i32,
            height as i32,
            stride as i32,
            Format::Xrgb8888,
            qh,
            (),
        );
        self.allocated_buffers.insert(buffer.id(), (offset, info));
        self.blocks.push((offset, buffer_size));
        debug!("buffer allocated");
        debug!("allocator state: {self:?}");
        buffer
    }

    /// Remove a buffer from the allocated memory.
    fn free_buffer(&mut self, buf_id: &ObjectId) {
        debug!("freeing buffer");
        let (offset, _) = self.allocated_buffers.remove(buf_id).unwrap();
        self.blocks.retain(|&(beg, _)| beg != offset);
    }

    /// Called when the compositor says that a buffer is no longer needed.
    pub fn buffer_released(&mut self, buffer: wl_buffer::WlBuffer) {
        let (_, info) = self.allocated_buffers.get(&buffer.id()).unwrap();
        self.available_buffer = Some((buffer, info.clone()));
    }

    pub fn get_buffer_data(&mut self, buf_id: &ObjectId) -> &mut [u32] {
        let (offset, info) = self.allocated_buffers.get(buf_id).unwrap();
        let size = info.height * info.width;
        debug!(
            "Requesting memory from address {offset} to {}",
            offset + size * 4
        );
        unsafe { from_raw_parts_mut((self.address as *mut u32).add(*offset / 4), size) }
    }
}
