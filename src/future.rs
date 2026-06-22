use std::{
    future::{Future, poll_fn},
    task::Poll,
};

pub async fn race<T, Left, Right>(left: Left, right: Right) -> T
where
    Left: Future<Output = T>,
    Right: Future<Output = T>,
{
    let mut left = std::pin::pin!(left);
    let mut right = std::pin::pin!(right);

    poll_fn(|cx| {
        if let Poll::Ready(output) = left.as_mut().poll(cx) {
            return Poll::Ready(output);
        }

        if let Poll::Ready(output) = right.as_mut().poll(cx) {
            return Poll::Ready(output);
        }

        Poll::Pending
    })
    .await
}
