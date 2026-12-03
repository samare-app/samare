// SPDX-License-Identifier: GPL-3.0-or-later

//! Send window: the quarter of an hour in which a packet left its author.
//!
//! The number is `floor((unix_seconds - r) / 900)`, where `r` is drawn at
//! random between 0 and 899 seconds. The offset blurs the exact send time.
//! It is drawn once per message: all the fragments of a message leave
//! together, and windows drawn per fragment would reveal the send time
//! through the share of fragments that fall in the previous window.

use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use super::PacketError;
use super::sizes::{WINDOW_LEN, WINDOW_SECONDS};

/// A source of time, injectable for tests and the mesh simulator.
pub trait Clock {
    /// Seconds since the Unix epoch, in UTC.
    fn unix_seconds(&self) -> u64;
}

/// The device clock. A time before 1970 reads as 0.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn unix_seconds(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs())
    }
}

/// Random offset subtracted from the time before computing the window.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct WindowOffset(u16);

impl WindowOffset {
    /// Offset in seconds, from 0 to 899. `None` outside this range.
    pub fn new(seconds: u16) -> Option<Self> {
        (u64::from(seconds) < WINDOW_SECONDS).then_some(Self(seconds))
    }

    /// Draws an offset uniformly from the operating system random generator.
    pub fn random() -> Result<Self, PacketError> {
        loop {
            // 10 random bits, values above 899 are drawn again: uniform.
            let draw = getrandom::u32().map_err(|_| PacketError::Random)? & 0x3ff;
            if let Some(offset) = u16::try_from(draw).ok().and_then(Self::new) {
                return Ok(offset);
            }
        }
    }

    /// Offset in seconds.
    pub fn seconds(self) -> u16 {
        self.0
    }
}

impl fmt::Debug for WindowOffset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("WindowOffset(..)")
    }
}

/// Number of a send window of 15 minutes since the Unix epoch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Window(u32);

impl Window {
    /// Window of a message sent at `unix_seconds` with this offset.
    ///
    /// A time earlier than the offset gives window 0. The number saturates
    /// at `u32::MAX`, some 122 000 years from now.
    pub fn at(unix_seconds: u64, offset: WindowOffset) -> Self {
        let shifted = unix_seconds.saturating_sub(u64::from(offset.seconds()));
        Self(u32::try_from(shifted / WINDOW_SECONDS).unwrap_or(u32::MAX))
    }

    /// Window for a new message: reads the clock and draws a fresh offset.
    ///
    /// Call it once per message and give the result to all its fragments.
    pub fn for_new_message(clock: &impl Clock) -> Result<Self, PacketError> {
        Ok(Self::at(clock.unix_seconds(), WindowOffset::random()?))
    }

    /// Window with this number, as read from a header.
    pub fn from_number(number: u32) -> Self {
        Self(number)
    }

    /// Number of the window.
    pub fn number(self) -> u32 {
        self.0
    }

    /// Big-endian encoding, as in the header.
    pub fn to_bytes(self) -> [u8; WINDOW_LEN] {
        self.0.to_be_bytes()
    }

    /// Reads the big-endian encoding of the header.
    pub fn from_bytes(bytes: [u8; WINDOW_LEN]) -> Self {
        Self(u32::from_be_bytes(bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FixedClock(u64);

    impl Clock for FixedClock {
        fn unix_seconds(&self) -> u64 {
            self.0
        }
    }

    fn offset(seconds: u16) -> WindowOffset {
        WindowOffset::new(seconds).unwrap()
    }

    #[test]
    fn offset_range() {
        assert!(WindowOffset::new(0).is_some());
        assert!(WindowOffset::new(899).is_some());
        assert!(WindowOffset::new(900).is_none());
        assert!(WindowOffset::new(u16::MAX).is_none());
    }

    #[test]
    fn random_offset_stays_in_range() {
        for _ in 0..1000 {
            assert!(u64::from(WindowOffset::random().unwrap().seconds()) < WINDOW_SECONDS);
        }
    }

    #[test]
    fn window_boundaries() {
        assert_eq!(Window::at(0, offset(0)).number(), 0);
        assert_eq!(Window::at(899, offset(0)).number(), 0);
        assert_eq!(Window::at(900, offset(0)).number(), 1);
        assert_eq!(Window::at(900, offset(1)).number(), 0);
        assert_eq!(Window::at(1799, offset(899)).number(), 1);
        // Earlier than the offset: window 0, no wrap.
        assert_eq!(Window::at(10, offset(899)).number(), 0);
        assert_eq!(Window::at(u64::MAX, offset(0)).number(), u32::MAX);
    }

    #[test]
    fn offset_moves_back_at_most_one_window() {
        let clock = FixedClock(1_764_720_000);
        let now = Window::at(clock.0, offset(0)).number();
        for _ in 0..100 {
            let drawn = Window::for_new_message(&clock).unwrap().number();
            assert!(drawn == now || drawn + 1 == now);
        }
    }

    #[test]
    fn bytes_round_trip() {
        let window = Window::from_number(0x0102_0304);
        assert_eq!(window.to_bytes(), [1, 2, 3, 4]);
        assert_eq!(Window::from_bytes(window.to_bytes()), window);
    }

    #[test]
    fn system_clock_is_after_2025() {
        // 2025-01-01T00:00:00Z
        assert!(SystemClock.unix_seconds() > 1_735_689_600);
    }

    #[test]
    fn debug_hides_the_offset() {
        assert_eq!(format!("{:?}", offset(123)), "WindowOffset(..)");
    }
}
