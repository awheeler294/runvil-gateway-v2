//! A take's transcript logic (S-23.7), ported from Vinnie's
//! `stt/api/src/take/`: the kept audio and its 30-second limit ([`pcm`]),
//! the interim text split into finalized, agreed and tentative parts
//! ([`interim`], [`live_prefix`], [`window`]), where agreed text never
//! shrinks, and the token agreement that lines up overlapping passes
//! ([`agreement`]). The take itself, its state and the accurate passes come
//! in milestone 20.8.

mod agreement;
mod interim;
mod live_prefix;
mod pcm;
mod text;
mod window;

pub(crate) use interim::SPEECH_TAIL_SAMPLES;
