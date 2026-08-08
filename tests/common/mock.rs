#![allow(dead_code)]

//! Shared injectable test transports for the integration tests.
//!
//! `MockNetlink` records sends and group joins and plays back scripted
//! datagrams; `MockRaw` does the same for the AF_NFC data plane. The same
//! helpers are used by every integration test file.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::io;
use std::rc::Rc;

use linux_nfc::ctrl::NetlinkTransport;
use linux_nfc::rawsock::RawSocketTransport;

/// Shared, inspectable state of [`MockNetlink`].
#[derive(Default)]
pub struct NetlinkState {
    pub sent: Rc<RefCell<Vec<Vec<u8>>>>,
    pub inbound: Rc<RefCell<VecDeque<Vec<u8>>>>,
    pub nowait: Rc<RefCell<VecDeque<Vec<u8>>>>,
    pub join_calls: Rc<RefCell<Vec<u32>>>,
}

/// Scripted generic-netlink transport.
pub struct MockNetlink {
    pub state: NetlinkState,
}

impl MockNetlink {
    pub fn new() -> (Self, NetlinkState) {
        let state = NetlinkState::default();
        let transport = MockNetlink {
            state: NetlinkState {
                sent: Rc::clone(&state.sent),
                inbound: Rc::clone(&state.inbound),
                nowait: Rc::clone(&state.nowait),
                join_calls: Rc::clone(&state.join_calls),
            },
        };
        (transport, state)
    }
}

impl NetlinkState {
    pub fn script(&self, datagrams: Vec<Vec<u8>>) {
        self.inbound.borrow_mut().extend(datagrams);
    }
    pub fn script_nowait(&self, datagrams: Vec<Vec<u8>>) {
        self.nowait.borrow_mut().extend(datagrams);
    }
    pub fn sent(&self) -> Vec<Vec<u8>> {
        self.sent.borrow().clone()
    }
    pub fn join_calls(&self) -> Vec<u32> {
        self.join_calls.borrow().clone()
    }
}

impl NetlinkTransport for MockNetlink {
    fn send(&mut self, msg: &[u8]) -> io::Result<()> {
        self.state.sent.borrow_mut().push(msg.to_vec());
        Ok(())
    }
    fn recv(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self.state.inbound.borrow_mut().pop_front() {
            Some(d) => {
                let n = d.len().min(buf.len());
                buf[..n].copy_from_slice(&d[..n]);
                Ok(n)
            }
            None => Err(io::Error::from(io::ErrorKind::WouldBlock)),
        }
    }
    fn recv_nowait(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self.state.nowait.borrow_mut().pop_front() {
            Some(d) => {
                let n = d.len().min(buf.len());
                buf[..n].copy_from_slice(&d[..n]);
                Ok(n)
            }
            None => Err(io::Error::from(io::ErrorKind::WouldBlock)),
        }
    }
    fn join_group(&mut self, group: u32) -> io::Result<()> {
        self.state.join_calls.borrow_mut().push(group);
        Ok(())
    }
}

/// Shared, inspectable state of [`MockRaw`].
#[derive(Default)]
pub struct RawState {
    pub sent: Rc<RefCell<Vec<Vec<u8>>>>,
    pub inbound: Rc<RefCell<VecDeque<Vec<u8>>>>,
    pub connect_calls: Rc<RefCell<usize>>,
}

/// Scripted AF_NFC raw-socket transport.
pub struct MockRaw {
    pub state: RawState,
}

impl MockRaw {
    pub fn new() -> (Self, RawState) {
        let state = RawState::default();
        let transport = MockRaw {
            state: RawState {
                sent: Rc::clone(&state.sent),
                inbound: Rc::clone(&state.inbound),
                connect_calls: Rc::clone(&state.connect_calls),
            },
        };
        (transport, state)
    }
}

impl RawState {
    pub fn script(&self, frames: Vec<Vec<u8>>) {
        self.inbound.borrow_mut().extend(frames);
    }
    pub fn sent(&self) -> Vec<Vec<u8>> {
        self.sent.borrow().clone()
    }
    pub fn connects(&self) -> usize {
        *self.connect_calls.borrow()
    }
}

impl RawSocketTransport for MockRaw {
    fn send(&mut self, data: &[u8]) -> io::Result<()> {
        self.state.sent.borrow_mut().push(data.to_vec());
        Ok(())
    }
    fn recv(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self.state.inbound.borrow_mut().pop_front() {
            Some(d) => {
                let n = d.len().min(buf.len());
                buf[..n].copy_from_slice(&d[..n]);
                Ok(n)
            }
            None => Err(io::Error::from(io::ErrorKind::WouldBlock)),
        }
    }
    fn connect(&mut self) -> io::Result<()> {
        *self.state.connect_calls.borrow_mut() += 1;
        Ok(())
    }
}

/// Patch the sequence-number field of a netlink message byte stream.
pub fn with_seq(mut bytes: Vec<u8>, seq: u32) -> Vec<u8> {
    bytes[8..12].copy_from_slice(&seq.to_ne_bytes());
    bytes
}

/// Patch the sequence field of every message in a concatenated dump.
pub fn dump_with_seq(concat: Vec<u8>, seq: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut off = 0usize;
    while off < concat.len() {
        let len = u32::from_ne_bytes(concat[off..off + 4].try_into().unwrap()) as usize;
        let mut msg = concat[off..off + len].to_vec();
        msg[8..12].copy_from_slice(&seq.to_ne_bytes());
        out.extend_from_slice(&msg);
        off += (len + 3) & !3;
    }
    out
}
