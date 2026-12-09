//! The storage task's queue: disk operations from the host always go before
//! requests from the web UI. Replies come back on each client's `ReplyChannel`.

use std::cell::Cell;
use std::collections::VecDeque;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

pub struct PriorityQueue<H, L> {
    lanes: Mutex<Lanes<H, L>>,
    ready: Condvar,
}

struct Lanes<H, L> {
    high: VecDeque<H>,
    low: VecDeque<L>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Item<H, L> {
    High(H),
    Low(L),
}

impl<H, L> Default for PriorityQueue<H, L> {
    fn default() -> Self {
        Self {
            lanes: Mutex::new(Lanes {
                high: VecDeque::new(),
                low: VecDeque::new(),
            }),
            ready: Condvar::new(),
        }
    }
}

impl<H, L> PriorityQueue<H, L> {
    pub fn push_high(&self, item: H) {
        self.lanes.lock().unwrap().high.push_back(item);
        self.ready.notify_one();
    }

    pub fn push_low(&self, item: L) {
        self.lanes.lock().unwrap().low.push_back(item);
        self.ready.notify_one();
    }

    /// The next item, high lane first, or `None` after `timeout` with nothing queued.
    pub fn pop(&self, timeout: Duration) -> Option<Item<H, L>> {
        let guard = self.lanes.lock().unwrap();
        let (mut lanes, _) = self
            .ready
            .wait_timeout_while(guard, timeout, |l| l.high.is_empty() && l.low.is_empty())
            .unwrap();
        match lanes.high.pop_front() {
            Some(item) => Some(Item::High(item)),
            None => lanes.low.pop_front().map(Item::Low),
        }
    }

    /// Lets a long low-priority job serve the high lane between its steps.
    pub fn pop_high(&self) -> Option<H> {
        self.lanes.lock().unwrap().high.pop_front()
    }
}

/// A reply, tagged with its request's sequence number.
struct Reply<R> {
    seq: u32,
    result: R,
}

/// Where the server sends one request's reply: put it in the request.
pub struct ReplyTo<R> {
    seq: u32,
    tx: Sender<Reply<R>>,
}

impl<R> ReplyTo<R> {
    pub fn send(self, result: R) {
        // Fails only if the client is gone; then nobody is waiting.
        let _ = self.tx.send(Reply {
            seq: self.seq,
            result,
        });
    }
}

/// One client's reply channel, reused for all its requests: queue a request
/// carrying `reply_to()`, then `wait()` for its reply. A reply that arrives after
/// its request timed out is dropped by sequence number. Not `Sync`: one waiter
/// per channel.
pub struct ReplyChannel<R> {
    seq: Cell<u32>,
    tx: Sender<Reply<R>>,
    rx: Receiver<Reply<R>>,
}

impl<R> Default for ReplyChannel<R> {
    fn default() -> Self {
        Self::new()
    }
}

impl<R> ReplyChannel<R> {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            seq: Cell::new(0),
            tx,
            rx,
        }
    }

    /// The reply address for a new request. Replies to earlier ones are dropped
    /// from now on.
    pub fn reply_to(&self) -> ReplyTo<R> {
        let seq = self.seq.get().wrapping_add(1);
        self.seq.set(seq);
        ReplyTo {
            seq,
            tx: self.tx.clone(),
        }
    }

    /// Waits up to `timeout` for the reply to the latest `reply_to()`. `None` on
    /// timeout.
    pub fn wait(&self, timeout: Duration) -> Option<R> {
        let seq = self.seq.get();
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            // `self.tx` keeps the channel connected, so this only fails on timeout.
            match self.rx.recv_timeout(left) {
                Ok(reply) if reply.seq == seq => return Some(reply.result),
                Ok(_) => {} // late reply to a request that timed out
                Err(_) => return None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHORT: Duration = Duration::from_millis(10);

    #[test]
    fn reply_is_returned() {
        let replies = ReplyChannel::<u8>::new();
        replies.reply_to().send(7);
        assert_eq!(replies.wait(SHORT), Some(7));
    }

    #[test]
    fn no_reply_times_out() {
        let replies = ReplyChannel::<u8>::new();
        drop(replies.reply_to());
        assert_eq!(replies.wait(SHORT), None);
    }

    #[test]
    fn late_reply_is_skipped() {
        let replies = ReplyChannel::<u8>::new();
        let late = replies.reply_to();
        assert_eq!(replies.wait(SHORT), None);
        // The first request's reply arrives only now, ahead of the second one's.
        let current = replies.reply_to();
        late.send(1);
        current.send(2);
        assert_eq!(replies.wait(SHORT), Some(2));
    }

    #[test]
    fn high_lane_goes_first() {
        let q = PriorityQueue::<u8, u8>::default();
        q.push_low(1);
        q.push_high(2);
        assert_eq!(q.pop(Duration::ZERO), Some(Item::High(2)));
        assert_eq!(q.pop(Duration::ZERO), Some(Item::Low(1)));
        assert_eq!(q.pop(Duration::ZERO), None);
    }

    #[test]
    fn pop_high_leaves_the_low_lane() {
        let q = PriorityQueue::<u8, u8>::default();
        q.push_low(1);
        assert_eq!(q.pop_high(), None);
        q.push_high(2);
        assert_eq!(q.pop_high(), Some(2));
        assert_eq!(q.pop(Duration::ZERO), Some(Item::Low(1)));
    }
}
