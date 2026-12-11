use axum::{
    extract::State,
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use tokio::sync::mpsc;

use crate::models::{AgentStatus, TaskSteps};

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct IncomingAgentEvent {
    pub agent: String,
    pub event: String,
    pub session_id: Option<String>,
    pub workspace: Option<String>,
    pub title: Option<String>,
    pub detail: Option<String>,
    pub timestamp: Option<i64>,
    pub pid: Option<u32>,
    /// The agent's project folder (hooks send it; watchers fill it in). Used to tell what a turn
    /// changed there, see `changes`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// When the current turn started, if the source knows (watchers do): the work log then
    /// counts the whole turn even if this app started in the middle of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_started_at: Option<i64>,
    /// See `AgentTask::headline` / `action` / `steps`. `None` keeps what the task already has.
    #[serde(default)]
    pub headline: Option<String>,
    #[serde(default)]
    pub action: Option<String>,
    #[serde(default)]
    pub steps: Option<TaskSteps>,
    /// A finished turn whose last reply hands the work back: the sentence that asks (see
    /// `agent_text::asks_user`). Decides between "完成" and "轮到你了".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asks: Option<String>,
    /// The turn ended with background work still going (the agent will come back by itself).
    #[serde(default)]
    pub background: bool,
    /// Raw hook payload bits (Claude Code / Codex / Antigravity hooks); turned into the three
    /// lines above by `agent_text::enrich_hook_event` and never stored.
    #[serde(default, skip_serializing)]
    pub transcript_path: Option<String>,
    #[serde(default, skip_serializing)]
    pub prompt: Option<String>,
    #[serde(default, skip_serializing)]
    pub message: Option<String>,
    #[serde(default, skip_serializing)]
    pub last_assistant_message: Option<String>,
    #[serde(default, skip_serializing)]
    pub tool_name: Option<String>,
    #[serde(default, skip_serializing)]
    pub tool_input: Option<serde_json::Value>,
}

impl IncomingAgentEvent {
    pub fn resolved_status(&self) -> AgentStatus {
        match self.event.trim().to_ascii_lowercase().as_str() {
            "start" | "sessionstart" | "working" | "pretooluse" | "posttooluse"
            | "preinvocation" | "postinvocation" | "activity" => AgentStatus::Working,
            "waiting" | "permissionrequest" | "notification" | "approval" => AgentStatus::Waiting,
            "done" | "stop" | "complete" | "completed" | "task_complete" => AgentStatus::Done,
            "error" | "failed" | "interrupt" | "aborted" => AgentStatus::Error,
            "idle" => AgentStatus::Idle,
            _ => AgentStatus::Working,
        }
    }
}

#[derive(Clone)]
struct ServerState {
    tx: mpsc::UnboundedSender<IncomingAgentEvent>,
}

pub fn build_router(tx: mpsc::UnboundedSender<IncomingAgentEvent>) -> Router {
    let state = ServerState { tx };
    Router::new()
        .route("/api/health", get(health_handler))
        .route("/api/event", post(event_handler))
        .route("/api/approval", post(approval_handler))
        .with_state(state)
}

async fn health_handler() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "ok": true,
        "service": "note4-ai-companion",
        "timestamp": Utc::now().timestamp()
    }))
}

/// Claude Code's PermissionRequest hook: may wait for 允许 / 拒绝 on the speaker.
async fn approval_handler(
    Json(req): Json<crate::approvals::ApprovalRequest>,
) -> Json<serde_json::Value> {
    Json(crate::approvals::wait_for_speaker(req).await)
}

async fn event_handler(
    State(state): State<ServerState>,
    Json(mut payload): Json<IncomingAgentEvent>,
) -> (StatusCode, Json<serde_json::Value>) {
    if payload.timestamp.is_none() {
        payload.timestamp = Some(Utc::now().timestamp());
    }
    let status = payload.resolved_status();
    let _ = state.tx.send(payload);
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "ok": true,
            "status": status
        })),
    )
}

pub async fn spawn_event_server(
    port: u16,
    tx: mpsc::UnboundedSender<IncomingAgentEvent>,
) -> anyhow::Result<u16> {
    let router = build_router(tx);
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(l) => l,
        Err(_) => {
            // Fallback to ephemeral localhost port if default is occupied
            tokio::net::TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0))).await?
        }
    };
    let bound_port = listener.local_addr()?.port();
    tokio::spawn(async move {
        if let Err(err) = axum::serve(listener, router).await {
            tracing::error!("Local event HTTP server stopped: {}", err);
        }
    });
    tracing::info!("Local Agent Hook HTTP server listening on 127.0.0.1:{}", bound_port);
    Ok(bound_port)
}

/// Checks if a PID is still alive on macOS/Unix (used for stale WORKING watchdog).
pub fn is_pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(unix)]
    {
        // `kill -0 <pid>` is safe, read-only, and zero-dependency
        std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    #[tokio::test]
    async fn event_endpoint_accepts_hook_payload() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let app = build_router(tx);

        let req = Request::builder()
            .method("POST")
            .uri("/api/event")
            .header("content-type", "application/json")
            .body(Body::from(
                r#"{"agent":"Antigravity","event":"Stop","workspace":"ai_display"}"#,
            ))
            .unwrap();

        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);

        let received = rx.recv().await.unwrap();
        assert_eq!(received.agent, "Antigravity");
        assert_eq!(received.resolved_status(), AgentStatus::Done);
        assert_eq!(received.workspace.as_deref(), Some("ai_display"));
    }
}
