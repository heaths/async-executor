use std::{
    future::Future,
    pin::Pin,
    time::{Duration, Instant},
};

/// Boxed timer future used by the portable time traits.
pub type TimeFuture<'a, T = ()> = Pin<Box<dyn Future<Output = T> + 'a>>;

/// Error returned when a timeout expires before the work completes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Elapsed {
    /// Deadline that was reached.
    pub deadline: Instant,
}

/// Optional deadline budget that can be tightened for child operations.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Budget {
    deadline: Option<Instant>,
}

impl Budget {
    /// Returns a budget with no deadline.
    pub const fn unlimited() -> Self {
        Self { deadline: None }
    }

    /// Returns a budget that expires at `deadline`.
    pub const fn until(deadline: Instant) -> Self {
        Self {
            deadline: Some(deadline),
        }
    }

    /// Returns a budget that expires `timeout` from the clock's current time.
    pub fn after<C>(clock: &C, timeout: Duration) -> Self
    where
        C: Clock + ?Sized,
    {
        Self::until(clock.now() + timeout)
    }

    /// Returns the configured deadline, if any.
    pub const fn deadline(self) -> Option<Instant> {
        self.deadline
    }

    /// Returns the remaining time before the deadline, saturating at zero.
    pub fn remaining<C>(self, clock: &C) -> Option<Duration>
    where
        C: Clock + ?Sized,
    {
        self.deadline
            .map(|deadline| deadline.saturating_duration_since(clock.now()))
    }

    /// Combines two budgets by keeping the earlier deadline.
    pub fn tighten(self, other: Self) -> Self {
        match (self.deadline, other.deadline) {
            (Some(left), Some(right)) => Self::until(left.min(right)),
            (Some(left), None) => Self::until(left),
            (None, Some(right)) => Self::until(right),
            (None, None) => Self::unlimited(),
        }
    }

    /// Derives a child budget that cannot outlive either budget.
    pub fn child<C>(self, clock: &C, timeout: Duration) -> Self
    where
        C: Clock + ?Sized,
    {
        self.tighten(Self::after(clock, timeout))
    }
}

/// A monotonic time source.
pub trait Clock {
    /// Returns the current monotonic instant.
    fn now(&self) -> Instant {
        Instant::now()
    }
}

/// A sleep/deadline capability that does not require `Send`.
pub trait Timer: Clock {
    /// Sleeps for at least `duration`.
    fn sleep(&self, duration: Duration) -> TimeFuture<'_>;

    /// Sleeps until `deadline`, based on the clock exposed by this timer.
    fn sleep_until(&self, deadline: Instant) -> TimeFuture<'_> {
        self.sleep(deadline.saturating_duration_since(self.now()))
    }
}

/// Resolves to the future output or [`Elapsed`] if `duration` expires first.
pub fn timeout<'a, T, F>(
    timer: &'a T,
    duration: Duration,
    future: F,
) -> TimeFuture<'a, Result<F::Output, Elapsed>>
where
    T: Timer + ?Sized,
    F: Future + 'a,
{
    timeout_at(timer, timer.now() + duration, future)
}

/// Resolves to the future output or [`Elapsed`] if `deadline` is reached first.
pub fn timeout_at<'a, T, F>(
    timer: &'a T,
    deadline: Instant,
    future: F,
) -> TimeFuture<'a, Result<F::Output, Elapsed>>
where
    T: Timer + ?Sized,
    F: Future + 'a,
{
    Box::pin(async move {
        crate::future::race(async move { Ok(future.await) }, async move {
            timer.sleep_until(deadline).await;
            Err(Elapsed { deadline })
        })
        .await
    })
}

/// Runs a future within the provided budget when one exists.
pub fn within_budget<'a, T, F>(
    timer: &'a T,
    budget: Budget,
    future: F,
) -> TimeFuture<'a, Result<F::Output, Elapsed>>
where
    T: Timer + ?Sized,
    F: Future + 'a,
{
    match budget.deadline() {
        Some(deadline) => timeout_at(timer, deadline, future),
        None => Box::pin(async move { Ok(future.await) }),
    }
}

#[cfg(test)]
mod tests {
    use super::Budget;
    use std::time::{Duration, Instant};

    #[test]
    fn unlimited_budget_has_no_deadline() {
        assert_eq!(Budget::unlimited().deadline(), None);
    }

    #[test]
    fn tighten_picks_earliest_deadline() {
        let now = Instant::now();
        let first = Budget::until(now + Duration::from_secs(5));
        let second = Budget::until(now + Duration::from_secs(1));

        assert_eq!(first.tighten(second).deadline(), second.deadline());
        assert_eq!(second.tighten(first).deadline(), second.deadline());
    }
}
