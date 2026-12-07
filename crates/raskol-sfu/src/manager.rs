//! In-memory registry of open rooms.
//!
//! Rooms are not persisted yet: `media.rooms` references `app.guilds` and
//! `app.channels`, which arrive with 007. Until then the worker owns the room
//! and mirrors presence to Redis, which is all the media path may touch.

use std::collections::HashMap;

use thiserror::Error;
use uuid::Uuid;

use crate::room::{Room, RoomError, RoomKind, RoomLimits};

/// Failures raised by the registry.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ManagerError {
    #[error("room not found")]
    NotFound,
    #[error("room is closed")]
    Closed,
    #[error(transparent)]
    Room(#[from] RoomError),
}

/// Open rooms, keyed by id.
#[derive(Debug, Default)]
pub struct RoomManager {
    rooms: HashMap<Uuid, Room>,
}

impl RoomManager {
    /// Creates an empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a room owned by `owner` and returns its id.
    pub fn create(&mut self, owner: Uuid, kind: RoomKind, limits: RoomLimits) -> Uuid {
        let id = Uuid::now_v7();
        self.rooms.insert(id, Room::new(id, owner, kind, limits));
        id
    }

    /// Looks a room up.
    pub fn get(&self, room_id: &Uuid) -> Option<&Room> {
        self.rooms.get(room_id)
    }

    /// Looks a room up for mutation.
    pub fn get_mut(&mut self, room_id: &Uuid) -> Option<&mut Room> {
        self.rooms.get_mut(room_id)
    }

    /// Closes a room and keeps it readable until it is evicted.
    pub fn close(&mut self, room_id: &Uuid, actor: Uuid) -> Result<(), ManagerError> {
        let room = self.rooms.get_mut(room_id).ok_or(ManagerError::NotFound)?;
        room.close(actor).map_err(|error| match error {
            RoomError::NotHost => ManagerError::Room(RoomError::NotHost),
            other => ManagerError::Room(other),
        })?;
        Ok(())
    }

    /// Removes a room from the registry.
    pub fn remove(&mut self, room_id: &Uuid) -> Option<Room> {
        self.rooms.remove(room_id)
    }

    /// Number of rooms currently registered.
    pub fn len(&self) -> usize {
        self.rooms.len()
    }

    /// Whether no room is registered.
    pub fn is_empty(&self) -> bool {
        self.rooms.is_empty()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use uuid::Uuid;

    use super::{ManagerError, RoomManager};
    use crate::room::{Role, RoomKind, RoomLimits};

    #[test]
    fn creates_and_looks_up_a_room() {
        let mut manager = RoomManager::new();
        let owner = Uuid::now_v7();
        let id = manager.create(owner, RoomKind::Link, RoomLimits::default());

        let room = manager.get(&id).expect("room");
        assert_eq!(room.owner(), owner);
        assert_eq!(room.role_of(owner), Some(Role::Host));
        assert_eq!(manager.len(), 1);
    }

    #[test]
    fn closing_marks_the_room_closed() {
        let mut manager = RoomManager::new();
        let owner = Uuid::now_v7();
        let id = manager.create(owner, RoomKind::Link, RoomLimits::default());

        manager.close(&id, owner).expect("close");
        assert!(manager.get(&id).expect("room").is_closed());
    }

    #[test]
    fn only_the_host_closes() {
        let mut manager = RoomManager::new();
        let owner = Uuid::now_v7();
        let id = manager.create(owner, RoomKind::Link, RoomLimits::default());

        assert!(matches!(
            manager.close(&id, Uuid::now_v7()),
            Err(ManagerError::Room(_))
        ));
    }

    #[test]
    fn missing_rooms_are_reported() {
        let mut manager = RoomManager::new();
        assert_eq!(
            manager.close(&Uuid::now_v7(), Uuid::now_v7()),
            Err(ManagerError::NotFound)
        );
    }

    #[test]
    fn removing_a_room_frees_the_id() {
        let mut manager = RoomManager::new();
        let id = manager.create(Uuid::now_v7(), RoomKind::DmCall, RoomLimits::default());
        assert!(manager.remove(&id).is_some());
        assert!(manager.is_empty());
    }
}
