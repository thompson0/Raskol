use std::fmt;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

macro_rules! define_id {
    ($name:ident, $doc:expr) => {
        #[doc = $doc]
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
        )]
        #[serde(transparent)]
        pub struct $name(Uuid);

        impl $name {
            /// Generates a new time-ordered UUIDv7 identifier.
            pub fn new() -> Self {
                Self(Uuid::now_v7())
            }

            /// Wraps an existing UUID.
            pub const fn from_uuid(id: Uuid) -> Self {
                Self(id)
            }

            /// Returns the underlying UUID.
            pub const fn as_uuid(self) -> Uuid {
                self.0
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }

        impl From<Uuid> for $name {
            fn from(value: Uuid) -> Self {
                Self(value)
            }
        }

        impl From<$name> for Uuid {
            fn from(value: $name) -> Self {
                value.0
            }
        }
    };
}

define_id!(UserId, "Strongly-typed UUIDv7 user identifier.");
define_id!(GuildId, "Strongly-typed UUIDv7 guild identifier.");
define_id!(ChannelId, "Strongly-typed UUIDv7 channel identifier.");
define_id!(
    ConversationId,
    "Strongly-typed UUIDv7 conversation identifier."
);
define_id!(MessageId, "Strongly-typed UUIDv7 message identifier.");
define_id!(RoomId, "Strongly-typed UUIDv7 media room identifier.");
define_id!(
    ParticipantId,
    "Strongly-typed UUIDv7 room participant session identifier."
);
define_id!(
    SessionId,
    "Strongly-typed UUIDv7 gateway session identifier."
);
define_id!(RequestId, "Strongly-typed UUIDv7 request/trace identifier.");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_ids_are_uuid_v7() {
        let id = UserId::new();
        assert_eq!(id.as_uuid().get_version_num(), 7);
    }
}
