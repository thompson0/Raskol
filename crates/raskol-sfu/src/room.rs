//! Room membership and publishing slots.
//!
//! This is the pure state machine behind RF-01/RF-02: who is in the room, who
//! may publish, and when the room refuses new participants. It holds no I/O and
//! no clock, so every rule is testable without a socket or a database.
//!
//! Persistence (`media.rooms`) waits for the guilds/channels tables of 007; the
//! worker keeps this state in memory and mirrors presence to Redis.

use std::collections::{BTreeMap, HashSet};

use thiserror::Error;
use uuid::Uuid;

/// Participants allowed per room (ADR-033).
pub const DEFAULT_MAX_PARTICIPANTS: u16 = 50;
/// Simultaneous publishers per room (ADR-033).
pub const DEFAULT_MAX_PUBLISHERS: u8 = 8;

/// Why a room operation was refused.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum RoomError {
    #[error("room is closed")]
    Closed,
    #[error("room is full")]
    Full,
    #[error("no free publisher slot")]
    PublishersFull,
    #[error("user is banned from this room")]
    Banned,
    #[error("user is not a participant")]
    NotParticipant,
    #[error("only the host may do that")]
    NotHost,
}

/// How the room was created. Only `Link` and `DmCall` exist until 007 adds voice
/// channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomKind {
    Link,
    DmCall,
}

/// What a participant may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Host,
    Participant,
    Viewer,
}

/// Capacity limits copied from the room configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoomLimits {
    pub max_participants: u16,
    pub max_publishers: u8,
}

impl Default for RoomLimits {
    fn default() -> Self {
        Self {
            max_participants: DEFAULT_MAX_PARTICIPANTS,
            max_publishers: DEFAULT_MAX_PUBLISHERS,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Member {
    role: Role,
    publishing: bool,
}

/// One room and its membership.
#[derive(Debug)]
pub struct Room {
    id: Uuid,
    owner: Uuid,
    kind: RoomKind,
    limits: RoomLimits,
    closed: bool,
    members: BTreeMap<Uuid, Member>,
    banned: HashSet<Uuid>,
}

impl Room {
    /// Creates an open room owned by `owner`.
    pub fn new(id: Uuid, owner: Uuid, kind: RoomKind, limits: RoomLimits) -> Self {
        let mut members = BTreeMap::new();
        members.insert(
            owner,
            Member {
                role: Role::Host,
                publishing: false,
            },
        );

        Self {
            id,
            owner,
            kind,
            limits,
            closed: false,
            members,
            banned: HashSet::new(),
        }
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn owner(&self) -> Uuid {
        self.owner
    }

    pub fn kind(&self) -> RoomKind {
        self.kind
    }

    pub fn limits(&self) -> RoomLimits {
        self.limits
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// Participants currently in the room.
    pub fn participants(&self) -> usize {
        self.members.len()
    }

    /// Participants with an active publishing slot.
    pub fn publishers(&self) -> usize {
        self.members
            .values()
            .filter(|member| member.publishing)
            .count()
    }

    /// Whether `user` is in the room, with their role.
    pub fn role_of(&self, user: Uuid) -> Option<Role> {
        self.members.get(&user).map(|member| member.role)
    }

    /// Adds a participant. Joining twice is a no-op, which keeps reconnects safe.
    pub fn join(&mut self, user: Uuid, role: Role) -> Result<(), RoomError> {
        if self.closed {
            return Err(RoomError::Closed);
        }
        if self.banned.contains(&user) {
            return Err(RoomError::Banned);
        }
        if self.members.contains_key(&user) {
            return Ok(());
        }
        if self.members.len() >= usize::from(self.limits.max_participants) {
            return Err(RoomError::Full);
        }

        self.members.insert(
            user,
            Member {
                role,
                publishing: false,
            },
        );
        Ok(())
    }

    /// Removes a participant; their publishing slot is released with them.
    pub fn leave(&mut self, user: Uuid) -> Result<(), RoomError> {
        match self.members.remove(&user) {
            Some(_) => Ok(()),
            None => Err(RoomError::NotParticipant),
        }
    }

    /// Takes or releases a publishing slot.
    pub fn set_publishing(&mut self, user: Uuid, publishing: bool) -> Result<(), RoomError> {
        if self.closed {
            return Err(RoomError::Closed);
        }

        let Some(member) = self.members.get(&user).copied() else {
            return Err(RoomError::NotParticipant);
        };
        if member.role == Role::Viewer {
            return Err(RoomError::NotParticipant);
        }
        if member.publishing == publishing {
            return Ok(());
        }
        if publishing && self.publishers() >= usize::from(self.limits.max_publishers) {
            return Err(RoomError::PublishersFull);
        }

        if let Some(entry) = self.members.get_mut(&user) {
            entry.publishing = publishing;
        }
        Ok(())
    }

    /// Bans a user, removing them and freeing their slot. Only the host may ban.
    pub fn ban(&mut self, actor: Uuid, target: Uuid) -> Result<(), RoomError> {
        if self.role_of(actor) != Some(Role::Host) {
            return Err(RoomError::NotHost);
        }

        self.members.remove(&target);
        self.banned.insert(target);
        Ok(())
    }

    /// Closes the room. Idempotent; participants stay readable until evicted.
    pub fn close(&mut self, actor: Uuid) -> Result<(), RoomError> {
        if actor != self.owner && self.role_of(actor) != Some(Role::Host) {
            return Err(RoomError::NotHost);
        }

        self.closed = true;
        for member in self.members.values_mut() {
            member.publishing = false;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::{Role, Room, RoomError, RoomKind, RoomLimits};
    use uuid::Uuid;

    fn room(limits: RoomLimits) -> (Uuid, Room) {
        let owner = Uuid::now_v7();
        (
            owner,
            Room::new(Uuid::now_v7(), owner, RoomKind::Link, limits),
        )
    }

    #[test]
    fn the_owner_joins_as_host_and_room_starts_empty_of_publishers() {
        let (owner, room) = room(RoomLimits::default());
        assert_eq!(room.role_of(owner), Some(Role::Host));
        assert_eq!(room.participants(), 1);
        assert_eq!(room.publishers(), 0);
    }

    #[test]
    fn joining_twice_is_a_no_op() {
        let (_owner, mut room) = room(RoomLimits::default());
        let guest = Uuid::now_v7();

        room.join(guest, Role::Participant).expect("first join");
        room.join(guest, Role::Participant).expect("second join");
        assert_eq!(room.participants(), 2);
    }

    #[test]
    fn refuses_beyond_the_participant_limit() {
        let (_owner, mut room) = room(RoomLimits {
            max_participants: 2,
            max_publishers: 1,
        });

        room.join(Uuid::now_v7(), Role::Participant)
            .expect("second");
        assert_eq!(
            room.join(Uuid::now_v7(), Role::Participant),
            Err(RoomError::Full)
        );
    }

    #[test]
    fn publisher_slots_are_capped_and_released() {
        let (_owner, mut room) = room(RoomLimits {
            max_participants: 10,
            max_publishers: 1,
        });
        let first = Uuid::now_v7();
        let second = Uuid::now_v7();
        room.join(first, Role::Participant).expect("join first");
        room.join(second, Role::Participant).expect("join second");

        room.set_publishing(first, true).expect("first publishes");
        assert_eq!(
            room.set_publishing(second, true),
            Err(RoomError::PublishersFull)
        );

        room.leave(first).expect("first leaves");
        room.set_publishing(second, true)
            .expect("slot is free again");
        assert_eq!(room.publishers(), 1);
    }

    #[test]
    fn viewers_cannot_publish() {
        let (_owner, mut room) = room(RoomLimits::default());
        let viewer = Uuid::now_v7();
        room.join(viewer, Role::Viewer).expect("join");
        assert_eq!(
            room.set_publishing(viewer, true),
            Err(RoomError::NotParticipant)
        );
    }

    #[test]
    fn banning_removes_the_member_and_blocks_reentry() {
        let (owner, mut room) = room(RoomLimits::default());
        let guest = Uuid::now_v7();
        room.join(guest, Role::Participant).expect("join");

        room.ban(owner, guest).expect("host bans");
        assert_eq!(room.participants(), 1);
        assert_eq!(room.join(guest, Role::Participant), Err(RoomError::Banned));
    }

    #[test]
    fn only_the_host_can_ban_or_close() {
        let (_owner, mut room) = room(RoomLimits::default());
        let guest = Uuid::now_v7();
        room.join(guest, Role::Participant).expect("join");

        assert_eq!(room.ban(guest, Uuid::now_v7()), Err(RoomError::NotHost));
        assert_eq!(room.close(guest), Err(RoomError::NotHost));
    }

    #[test]
    fn closing_frees_every_publisher_and_refuses_new_joins() {
        let (owner, mut room) = room(RoomLimits::default());
        room.set_publishing(owner, true).expect("publish");

        room.close(owner).expect("close");
        assert!(room.is_closed());
        assert_eq!(room.publishers(), 0);
        assert_eq!(
            room.join(Uuid::now_v7(), Role::Participant),
            Err(RoomError::Closed)
        );
    }
}
