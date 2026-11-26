//! Core domain identifiers, errors, and I/O-free abstractions for Drocsid.

pub mod error;
pub mod ids;

pub use error::DomainError;
pub use ids::{
    ChannelId, ConversationId, GuildId, MessageId, ParticipantId, RequestId, RoomId, SessionId,
    UserId,
};
