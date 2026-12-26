//! The lock on our table. The kernel gives a table an owner: the netlink
//! socket that asked for it. While that socket is open, nobody else can change
//! or delete the table, root included. When it closes, whatever the reason,
//! the table stays as it is (`persist`) and can be taken over.

use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

use crate::rules::TABLE;

const NFNL_MSG_BATCH_BEGIN: u16 = 0x10;
const NFNL_MSG_BATCH_END: u16 = 0x11;
const NFNL_SUBSYS_NFTABLES: u16 = 10;
const NFT_MSG_NEWTABLE: u16 = 0;
const NFTA_TABLE_NAME: u16 = 1;
const NFTA_TABLE_FLAGS: u16 = 2;
const NFT_TABLE_F_OWNER: u32 = 0x2;
const NFT_TABLE_F_PERSIST: u32 = 0x4;

/// Holds the table for as long as it lives.
pub struct Lock {
    _socket: OwnedFd,
}

/// Takes the table over. It has to be there, with the flag `persist` and
/// without an owner.
pub fn take() -> io::Result<Lock> {
    // SAFETY: a new descriptor, checked, and owned by nobody else.
    let socket = unsafe {
        let fd = libc::socket(
            libc::AF_NETLINK,
            libc::SOCK_RAW | libc::SOCK_CLOEXEC,
            libc::NETLINK_NETFILTER,
        );
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        OwnedFd::from_raw_fd(fd)
    };
    let limit = libc::timeval {
        tv_sec: 10,
        tv_usec: 0,
    };
    // SAFETY: the pointer and the length are those of `limit`.
    let set = unsafe {
        libc::setsockopt(
            socket.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_RCVTIMEO,
            (&raw const limit).cast(),
            size_of_val(&limit) as libc::socklen_t,
        )
    };
    if set != 0 {
        return Err(io::Error::last_os_error());
    }

    let mut table = attribute(NFTA_TABLE_NAME, &[TABLE.as_bytes(), b"\0"].concat());
    table.extend(attribute(
        NFTA_TABLE_FLAGS,
        &(NFT_TABLE_F_OWNER | NFT_TABLE_F_PERSIST).to_be_bytes(),
    ));
    let mut batch = message(NFNL_MSG_BATCH_BEGIN, 0, 0, NFNL_SUBSYS_NFTABLES, &[]);
    batch.extend(message(
        NFNL_SUBSYS_NFTABLES << 8 | NFT_MSG_NEWTABLE,
        libc::NLM_F_ACK as u16,
        libc::NFPROTO_INET as u8,
        0,
        &table,
    ));
    batch.extend(message(NFNL_MSG_BATCH_END, 0, 0, NFNL_SUBSYS_NFTABLES, &[]));
    // SAFETY: the pointer and the length are those of `batch`. A netlink
    // socket without an address sends to the kernel.
    let sent = unsafe { libc::send(socket.as_raw_fd(), batch.as_ptr().cast(), batch.len(), 0) };
    if sent < 0 {
        return Err(io::Error::last_os_error());
    }

    // One answer: an nlmsghdr of 16 bytes, then the error as a negative i32,
    // 0 for none.
    let mut answer = [0u8; 4096];
    // SAFETY: the pointer and the length are those of `answer`.
    let got = unsafe {
        libc::recv(
            socket.as_raw_fd(),
            answer.as_mut_ptr().cast(),
            answer.len(),
            0,
        )
    };
    if got < 0 {
        return Err(io::Error::last_os_error());
    }
    let word = |at: usize| <[u8; 4]>::try_from(&answer[at..at + 4]).unwrap_or_default();
    if got < 20 || u16::from_ne_bytes([answer[4], answer[5]]) != libc::NLMSG_ERROR as u16 {
        return Err(io::Error::other("the kernel gave an answer that is none"));
    }
    match i32::from_ne_bytes(word(16)) {
        0 => Ok(Lock { _socket: socket }),
        error => Err(io::Error::from_raw_os_error(-error)),
    }
}

fn attribute(kind: u16, data: &[u8]) -> Vec<u8> {
    let length = (4 + data.len()) as u16;
    let mut bytes = [length.to_ne_bytes(), kind.to_ne_bytes()].concat();
    bytes.extend(data);
    bytes.resize(bytes.len().next_multiple_of(4), 0);
    bytes
}

fn message(kind: u16, flags: u16, family: u8, resource: u16, data: &[u8]) -> Vec<u8> {
    let mut bytes = ((16 + 4 + data.len()) as u32).to_ne_bytes().to_vec();
    bytes.extend(kind.to_ne_bytes());
    bytes.extend((libc::NLM_F_REQUEST as u16 | flags).to_ne_bytes());
    // The number and the sender of the message.
    bytes.extend([0; 8]);
    bytes.extend([family, 0]);
    bytes.extend(resource.to_be_bytes());
    bytes.extend(data);
    bytes
}
