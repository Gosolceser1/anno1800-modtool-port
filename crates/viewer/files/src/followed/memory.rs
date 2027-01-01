//! The memory of what is followed: the image of the exe, copied page by page on first use, and 0 elsewhere.
use std::collections::HashMap;

use super::Done;
use crate::program::Program;

const PAGE: usize = 0x1000;
const HEAP: u64 = 0x10_0000_0000;
const BLOCK: u64 = 0x10000;

pub(crate) struct Memory<'a> {
    program: &'a Program,
    pages: HashMap<u64, Vec<u8>>,
    heap: u64,
    thread: Option<u64>,
}

impl<'a> Memory<'a> {
    pub(crate) fn new(program: &'a Program) -> Self {
        Self { program, pages: HashMap::new(), heap: HEAP, thread: None }
    }

    fn page(&mut self, number: u64) -> &mut [u8] {
        let program = self.program;
        self.pages.entry(number).or_insert_with(|| {
            let mut page = vec![0; PAGE];
            program.fill(number * PAGE as u64, &mut page);
            page
        })
    }

    pub(super) fn read(&mut self, address: u64, into: &mut [u8]) {
        let (mut address, mut into) = (address, into);
        while !into.is_empty() {
            let at = address as usize % PAGE;
            let (first, rest) = into.split_at_mut(into.len().min(PAGE - at));
            first.copy_from_slice(&self.page(address / PAGE as u64)[at..at + first.len()]);
            address = address.wrapping_add(first.len() as u64);
            into = rest;
        }
    }

    pub(super) fn write(&mut self, address: u64, from: &[u8]) {
        let (mut address, mut from) = (address, from);
        while !from.is_empty() {
            let at = address as usize % PAGE;
            let (first, rest) = from.split_at(from.len().min(PAGE - at));
            self.page(address / PAGE as u64)[at..at + first.len()].copy_from_slice(first);
            address = address.wrapping_add(first.len() as u64);
            from = rest;
        }
    }

    pub(crate) fn bytes(&mut self, address: u64, size: usize) -> Vec<u8> {
        let mut found = vec![0; size];
        self.read(address, &mut found);
        found
    }

    /// The number of *size* bytes, at most 8, at *address*.
    pub(super) fn number(&mut self, address: u64, size: usize) -> u64 {
        let mut raw = [0; 8];
        self.read(address, &mut raw[..size]);
        u64::from_le_bytes(raw)
    }

    pub(crate) fn keep(&mut self, address: u64, value: u64, size: usize) {
        self.write(address, &value.to_le_bytes()[..size]);
    }

    /// The address of fresh memory, all 0.
    pub(crate) fn block(&mut self) -> u64 {
        self.heap += BLOCK;
        self.heap
    }

    /// Where GS points: a thread as Windows sets it up before any code runs. Its place 0x58 leads to the thread's own
    /// copy of the exe's thread data. The rest reads as 0.
    pub(super) fn thread(&mut self) -> Done<u64> {
        if let Some(own) = self.thread {
            return Ok(own);
        }
        let base = self.program.base;
        let header = base + self.number(base + 0x3c, 4);
        let directory = self.number(header + 24 + 112 + 9 * 8, 4); // IMAGE_DIRECTORY_ENTRY_TLS
        if directory == 0 {
            return Err("thread data without a directory of it".into());
        }
        let [first, last, index] = [0, 8, 16].map(|at| self.number(base + directory + at, 8));
        let [own, places, thread] = [(); 3].map(|()| self.block());
        let size =
            last.checked_sub(first).filter(|&own| own <= BLOCK).ok_or("thread data of no size")?;
        let data = self.bytes(first, size as usize);
        self.write(own, &data);
        let number = self.number(index, 4);
        self.keep(places + 8 * number, own, 8);
        self.keep(thread + 0x58, places, 8);
        self.thread = Some(thread);
        Ok(thread)
    }
}
