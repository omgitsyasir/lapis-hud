//! Lines on the wire, in the shapes of `lapis-ipc-types`: what the HUD sends and what it
//! makes of what the engine says.

use lapis_ipc_types::{
    is_attribute_key, AchievementUnlockedNotice, EmptyParams, ErrorObject, HelloParams,
    HelloResult, Invalid, Method, NotificationMethod, Request, Response,
    RunAttributesChangedNotice, SetRunAttributeParams, TakeSnapshotParams, Validate, JSONRPC,
    MAX_ATTRIBUTE_VALUE, PROTOCOL_VERSION,
};
use serde_json::{Map, Value};

use crate::attributes::RunAttributes;
use crate::config::Token;
use crate::query::MenuRequest;
use crate::sync::{self, SyncDataset, SyncUpdate};
use crate::unlock::AchievementUnlock;

/// The `id` of `hello`. Queries on the same connection count up from 1.
pub(crate) const HELLO_ID: u64 = 0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ServerNotification {
    AchievementUnlocked(AchievementUnlock),
    Suspended,
    Resumed,
    SyncStateChanged(SyncUpdate),
    ConflictDetected(SyncDataset),
    /// IPC 1.3: every attribute of the run.
    RunAttributesChanged(RunAttributes),
}

/// One line from the engine.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Incoming {
    HelloOk {
        protocol_version: u32,
        game_id: String,
        platform: Option<String>,
        /// `protocolMinor`, since IPC 1.3; `None` from older engines.
        protocol_minor: Option<u32>,
    },
    HelloError {
        code: Option<String>,
    },
    /// The answer to a query, by its `id`.
    Response {
        id: u64,
        body: Result<Value, ErrorObject>,
    },
    Notification(ServerNotification),
    /// Nothing the HUD acts on.
    Ignored,
}

/// The first line to send, with its newline.
pub(crate) fn encode_hello(token: &Token) -> Vec<u8> {
    let params = HelloParams {
        token: token.expose().to_owned(),
        protocol_version: Some(u64::from(PROTOCOL_VERSION)),
    };
    let hello = Request::new(
        Some(Value::from(HELLO_ID)),
        Method::Hello.as_str(),
        Some(params),
    );
    line(serde_json::to_value(hello))
}

/// A query as a line, with its newline. `params` is always there, `{}` when empty. A label,
/// or an attribute key or value, over the bounds is refused here, before anything is sent.
pub(crate) fn encode_query(number: u64, request: &MenuRequest) -> Result<Vec<u8>, Invalid> {
    let id = Some(Value::from(number));
    let empty = |method: Method| {
        let request = Request::new(id.clone(), method.as_str(), Some(EmptyParams {}));
        line(serde_json::to_value(request))
    };
    Ok(match request {
        MenuRequest::SessionInfo => empty(Method::SessionInfo),
        MenuRequest::AchievementSummary => empty(Method::AchievementSummary),
        MenuRequest::SetRunAttribute { key, value } => {
            // The engine checks these too (`run.invalidAttribute`); the HUD never sends one
            // it knows is refused. `value` is always written: `null` removes the attribute.
            if !is_attribute_key(key) {
                return Err(Invalid::new("key", "is not a valid attribute key"));
            }
            if value
                .as_ref()
                .is_some_and(|value| value.len() > MAX_ATTRIBUTE_VALUE)
            {
                return Err(Invalid::new("value", "is longer than 256 bytes"));
            }
            let mut params = SetRunAttributeParams {
                key: key.clone(),
                value: value.clone(),
            };
            params.validate()?;
            let method = Method::SetRunAttribute.as_str();
            line(serde_json::to_value(Request::new(id, method, Some(params))))
        }
        MenuRequest::TakeSnapshot { label } => {
            let mut params = TakeSnapshotParams {
                label: label.clone(),
            };
            params.validate()?;
            let method = Method::TakeSnapshot.as_str();
            line(serde_json::to_value(Request::new(id, method, Some(params))))
        }
    })
}

fn line(message: serde_json::Result<Value>) -> Vec<u8> {
    // Plain structs of strings and numbers always serialise.
    let mut line = message.unwrap_or_default().to_string().into_bytes();
    line.push(b'\n');
    line
}

/// `line` is without its newline; a trailing `\r` is accepted. While `handshake` is true the
/// answer with [`HELLO_ID`] is the answer to `hello` and no other answer is expected; after
/// it every numeric `id` is a query's.
pub(crate) fn decode(line: &[u8], handshake: bool) -> Incoming {
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    let Ok(Value::Object(message)) = serde_json::from_slice(line) else {
        return Incoming::Ignored;
    };
    if message.get("jsonrpc").and_then(Value::as_str) != Some(JSONRPC) {
        return Incoming::Ignored;
    }
    let id = match message.get("id") {
        None => return notification(&message),
        Some(id) => id.as_u64(),
    };
    let Some(id) = id.filter(|_| !message.contains_key("method")) else {
        return Incoming::Ignored;
    };
    let error = message.get("error").map(error_object);
    let message = Value::Object(message);
    let Ok(response) = serde_json::from_value::<Response<Value>>(message) else {
        // Only an error we can't read in full gets here.
        return match (error, handshake && id == HELLO_ID) {
            (Some(error), true) => hello_error(&error),
            (Some(error), false) => Incoming::Response {
                id,
                body: Err(error),
            },
            (None, _) => Incoming::Ignored,
        };
    };
    match (handshake, id == HELLO_ID) {
        (true, true) => hello(response, error),
        (true, false) => Incoming::Ignored,
        (false, _) => Incoming::Response {
            id,
            body: match error {
                Some(error) => Err(error),
                None => Ok(response.result.unwrap_or(Value::Null)),
            },
        },
    }
}

fn hello(response: Response<Value>, error: Option<ErrorObject>) -> Incoming {
    if let Some(error) = error {
        return hello_error(&error);
    }
    let result = response.result.unwrap_or(Value::Null);
    match serde_json::from_value::<HelloResult>(result) {
        Ok(result) => Incoming::HelloOk {
            protocol_version: result.protocol_version,
            game_id: result.game_id,
            platform: crate::unlock::filled(result.platform),
            protocol_minor: result.protocol_minor,
        },
        Err(_) => Incoming::Ignored,
    }
}

fn hello_error(error: &ErrorObject) -> Incoming {
    let code = error.data.as_ref().map(|data| data.code.clone());
    Incoming::HelloError { code }
}

/// The `error` member as `lapis-ipc-types` reads it, or as much of it as can be read.
fn error_object(error: &Value) -> ErrorObject {
    serde_json::from_value(error.clone()).unwrap_or_else(|_| {
        let code = error.get("code").and_then(Value::as_i64).unwrap_or(0);
        ErrorObject::plain(code, "")
    })
}

fn notification(message: &Map<String, Value>) -> Incoming {
    let method = message.get("method").and_then(Value::as_str);
    let params = || message.get("params").cloned().unwrap_or(Value::Null);
    let Some(method) = method.and_then(NotificationMethod::from_name) else {
        return Incoming::Ignored;
    };
    let told = match method {
        NotificationMethod::AchievementUnlocked => {
            let notice = serde_json::from_value::<AchievementUnlockedNotice>(params()).ok();
            match notice.and_then(AchievementUnlock::from_notice) {
                Some(unlock) => ServerNotification::AchievementUnlocked(unlock),
                None => return Incoming::Ignored,
            }
        }
        NotificationMethod::Suspended => ServerNotification::Suspended,
        NotificationMethod::Resumed => ServerNotification::Resumed,
        NotificationMethod::SyncStateChanged => match sync::update_from_notice(params()) {
            Some(update) => ServerNotification::SyncStateChanged(update),
            None => return Incoming::Ignored,
        },
        NotificationMethod::ConflictDetected => match sync::conflict_from_notice(params()) {
            Some(dataset) => ServerNotification::ConflictDetected(dataset),
            None => return Incoming::Ignored,
        },
        NotificationMethod::RunAttributesChanged => {
            match serde_json::from_value::<RunAttributesChangedNotice>(params()) {
                Ok(notice) => ServerNotification::RunAttributesChanged(RunAttributes::from_map(
                    notice.attributes,
                )),
                Err(_) => return Incoming::Ignored,
            }
        }
        // IPC 1.4 friend notices are not shown by the HUD.
        NotificationMethod::FriendPresenceChanged | NotificationMethod::FriendRequestReceived => {
            return Incoming::Ignored;
        }
    };
    Incoming::Notification(told)
}

impl From<ServerNotification> for crate::ClientEvent {
    fn from(told: ServerNotification) -> Self {
        match told {
            ServerNotification::AchievementUnlocked(unlock) => Self::AchievementUnlocked(unlock),
            ServerNotification::Suspended => Self::Suspended,
            ServerNotification::Resumed => Self::Resumed,
            ServerNotification::SyncStateChanged(update) => Self::SyncStateChanged(update),
            ServerNotification::ConflictDetected(dataset) => Self::ConflictDetected { dataset },
            ServerNotification::RunAttributesChanged(map) => Self::RunAttributesChanged(map),
        }
    }
}

#[cfg(test)]
#[path = "wire_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "wire_attribute_tests.rs"]
mod attribute_tests;
