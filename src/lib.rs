pub mod allocator;

#[derive(PartialEq, Clone, Debug)]
pub struct BufferInfo {
    pub height: usize,
    pub width: usize,
}
