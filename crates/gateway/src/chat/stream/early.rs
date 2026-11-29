//! The early stream of a streamed request whose reply is slow (S-8.2).

use std::collections::VecDeque;

use axum::body::{Body, Bytes};

use super::super::limits::Clock;
use super::super::upstream::{Fetched, Pending};
use super::{Events, KEEP_ALIVE, Plain, Shape, read};

/// Where an early stream is (S-8.2).
#[derive(Debug)]
enum Early {
    /// Just started: a keep-alive goes out at once, with the headers.
    Start(Pending, Clock, String),
    /// Waiting for the model server's reply or error.
    Waiting(Pending, Clock, String),
    /// Relaying its event stream.
    Events(Events),
    /// Relaying a reply that is not a stream, as its bytes.
    Plain(Plain),
    /// Sending what is left.
    Ending(VecDeque<Bytes>),
}

/// The body of an early stream (S-8.2) on the route `shape` names, `model`
/// naming what is reached (`llama-server for model <name>`, or the
/// provider): a keep-alive at once and after each keep-alive interval
/// while `pending` is on its way; then the reply's stream, relayed as
/// [`super::events`] relays it, or a reply that is not a stream as its
/// bytes, within `clock`'s limits; or the error (a late first word's 504
/// included, S-8.5) as the route's one error event ([`Shape::early_error`]).
pub(in crate::chat) fn early(pending: Pending, clock: Clock, model: &str, shape: Shape) -> Body {
    let state = Early::Start(pending, clock, model.to_owned());
    let stream = futures_util::stream::unfold(Some(state), move |state| async move {
        let mut state = state?;
        loop {
            state = match state {
                Early::Start(pending, clock, model) => {
                    let next = Early::Waiting(pending, clock, model);
                    return Some((Ok(Bytes::from_static(KEEP_ALIVE)), Some(next)));
                }
                Early::Waiting(mut pending, clock, model) => {
                    match pending.wait(clock.keepalive()).await {
                        None => {
                            let next = Early::Waiting(pending, clock, model);
                            return Some((Ok(Bytes::from_static(KEEP_ALIVE)), Some(next)));
                        }
                        Some(Ok(Fetched::Passed { reply, streamed })) => {
                            let shape = shape.for_status(reply.status().as_u16());
                            if streamed {
                                Early::Events(Events::new(read(reply), clock, &model, shape))
                            } else {
                                Early::Plain(Plain::new(read(reply), clock, shape))
                            }
                        }
                        Some(Ok(Fetched::Translated { reply, translation })) => Early::Events(
                            Events::new(read(reply), clock, &model, shape).translating(translation),
                        ),
                        Some(Ok(Fetched::Whole(bytes))) => Early::Ending(VecDeque::from([bytes])),
                        Some(Err(error)) => {
                            Early::Ending(VecDeque::from(shape.early_error(&error)))
                        }
                    }
                }
                Early::Events(mut events) => {
                    let bytes = events.next().await?;
                    return Some((Ok(bytes), Some(Early::Events(events))));
                }
                Early::Plain(mut plain) => {
                    return match plain.next().await? {
                        Ok(bytes) => Some((Ok(bytes), Some(Early::Plain(plain)))),
                        Err(error) => Some((Err(error), None)),
                    };
                }
                Early::Ending(mut left) => {
                    let bytes = left.pop_front()?;
                    return Some((Ok(bytes), Some(Early::Ending(left))));
                }
            };
        }
    });
    Body::from_stream(stream)
}
