//! Conformance trace recorder for `specs/EditorState.tla`.
//!
//! Executes real `DiagramEditor` transitions, abstracts the resulting Rust state into the
//! `EditorState.tla` state space, and writes JSON Lines observations consumed by `everystate conform`.

use std::fs::{self, File};
use std::io::{BufWriter, Write as _};
use std::path::Path;

use jalur_core::{DiagramEditor, EditAction, EditorSnapshot};
use serde_json::{Map, Value, json};

struct TraceWriter {
    writer: BufWriter<File>,
}

impl TraceWriter {
    fn create(path: &Path) -> Result<Self, String> {
        let file = File::create(path)
            .map_err(|e| format!("failed creating trace {}: {e}", path.display()))?;
        Ok(Self {
            writer: BufWriter::new(file),
        })
    }

    fn init(&mut self, state: Value) -> Result<(), String> {
        self.write_value(&json!({ "state": state }))
    }

    fn step(
        &mut self,
        action: &str,
        params: Option<Vec<Value>>,
        state: Value,
    ) -> Result<(), String> {
        let mut obj = Map::new();
        obj.insert("action".to_owned(), Value::String(action.to_owned()));
        if let Some(p) = params {
            obj.insert("params".to_owned(), Value::Array(p));
        }
        obj.insert("state".to_owned(), state);
        self.write_value(&Value::Object(obj))
    }

    fn write_value(&mut self, value: &Value) -> Result<(), String> {
        serde_json::to_writer(&mut self.writer, value)
            .map_err(|e| format!("failed serializing trace observation: {e}"))?;
        self.writer
            .write_all(b"\n")
            .map_err(|e| format!("failed writing trace newline: {e}"))
    }

    fn finish(mut self) -> Result<(), String> {
        self.writer
            .flush()
            .map_err(|e| format!("failed flushing trace: {e}"))
    }
}

fn pairs_json(pairs: &[(u8, u8)]) -> Vec<Value> {
    pairs
        .iter()
        .map(|&(from, to)| json!({ "from": from, "to": to }))
        .collect()
}

fn snap_json(snap: &EditorSnapshot) -> Value {
    json!({
        "nodeLanes": snap.node_lanes,
        "edges": pairs_json(&snap.edges),
        "bends": pairs_json(&snap.pinned_bends),
    })
}

fn abstract_editor(ed: &DiagramEditor) -> Value {
    let history: Vec<Value> = ed.history.iter().map(snap_json).collect();
    json!({
        "nodeLanes": ed.node_lanes,
        "edges": pairs_json(&ed.edges),
        "bends": pairs_json(&ed.pinned_bends),
        "history": history,
    })
}

fn apply_and_record(
    ed: &mut DiagramEditor,
    trace: &mut TraceWriter,
    act: EditAction,
) -> Result<(), String> {
    ed.apply_edit(act)
        .map_err(|e| format!("EditorState conformance step {act:?} failed: {e}"))?;
    ed.check_invariants()?;
    let (name, params) = match act {
        EditAction::AddNode { lane } => ("AddNode", Some(vec![json!(lane)])),
        EditAction::MoveNode { node, to_lane } => {
            ("MoveNode", Some(vec![json!(node), json!(to_lane)]))
        }
        EditAction::Connect { from, to } => ("Connect", Some(vec![json!(from), json!(to)])),
        EditAction::Disconnect { from, to } => ("Disconnect", Some(vec![json!(from), json!(to)])),
        EditAction::PinBend { from, to } => ("PinBend", Some(vec![json!(from), json!(to)])),
        EditAction::ClearBend { from, to } => ("ClearBend", Some(vec![json!(from), json!(to)])),
        EditAction::Undo => ("Undo", None),
    };
    trace.step(name, params, abstract_editor(ed))
}

/// Emits conformance traces for `specs/EditorState.tla` into `traces_dir`.
pub(crate) fn write_core_traces(traces_dir: &Path) -> Result<(), String> {
    fs::create_dir_all(traces_dir)
        .map_err(|e| format!("failed creating traces dir {}: {e}", traces_dir.display()))?;
    let path = traces_dir.join("EditorState.jsonl");
    let mut ed = DiagramEditor::new(2, 2, 1);
    let mut trace = TraceWriter::create(&path)?;
    trace.init(abstract_editor(&ed))?;

    let steps = [
        EditAction::AddNode { lane: 0 },
        EditAction::AddNode { lane: 1 },
        EditAction::Connect { from: 0, to: 1 },
        EditAction::PinBend { from: 0, to: 1 },
        // Moving node 1 clears its incident pinned bend.
        EditAction::MoveNode {
            node: 1,
            to_lane: 0,
        },
        // Undo restores lane 1 and pinned bend (0 -> 1).
        EditAction::Undo,
        // Clear bend explicitly, then re-pin and disconnect (must not leave orphan bend).
        EditAction::ClearBend { from: 0, to: 1 },
        EditAction::PinBend { from: 0, to: 1 },
        EditAction::Connect { from: 1, to: 0 },
        EditAction::PinBend { from: 1, to: 0 },
        EditAction::Disconnect { from: 0, to: 1 },
        EditAction::Undo,
        EditAction::MoveNode {
            node: 0,
            to_lane: 1,
        },
        EditAction::Disconnect { from: 1, to: 0 },
        EditAction::Disconnect { from: 0, to: 1 },
    ];

    for act in steps {
        apply_and_record(&mut ed, &mut trace, act)?;
    }

    // Verify illegal edits are refused without mutating state.
    if ed.apply_edit(EditAction::AddNode { lane: 0 }).is_ok() {
        return Err("expected AddNode past max_nodes to be refused".to_owned());
    }
    if ed
        .apply_edit(EditAction::Connect { from: 0, to: 0 })
        .is_ok()
    {
        return Err("expected self-loop Connect to be refused".to_owned());
    }
    if ed
        .apply_edit(EditAction::PinBend { from: 0, to: 1 })
        .is_ok()
    {
        return Err("expected PinBend on missing edge to be refused".to_owned());
    }

    trace.finish()
}
