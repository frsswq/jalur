---- MODULE EditorState ----
EXTENDS Sequences, Naturals

CONSTANTS LaneCount, MaxNodes, MaxUndo

VARIABLES
    nodeLanes,
    edges,
    bends,
    history

vars == <<nodeLanes, edges, bends, history>>

Lanes == 0..(LaneCount - 1)
Nodes == 0..(MaxNodes - 1)

Pair(u, v) == [from |-> u, to |-> v]

SeqContains(seq, item) ==
    \E i \in 1..Len(seq) : seq[i] = item

RemoveItem(seq, item) ==
    SelectSeq(seq, LAMBDA x : x /= item)

RemoveIncident(seq, node) ==
    SelectSeq(seq, LAMBDA x : x.from /= node /\ x.to /= node)

TrimHistory(seq) ==
    IF MaxUndo = 0 THEN <<>>
    ELSE IF Len(seq) > MaxUndo THEN SubSeq(seq, 2, Len(seq))
    ELSE seq

CurrentSnapshot ==
    [nodeLanes |-> nodeLanes, edges |-> edges, bends |-> bends]

PushUndo ==
    IF MaxUndo = 0 THEN <<>>
    ELSE TrimHistory(Append(history, CurrentSnapshot))

Init ==
    /\ nodeLanes = <<>>
    /\ edges = <<>>
    /\ bends = <<>>
    /\ history = <<>>

\* DiagramEditor::apply_edit(EditAction::AddNode { lane })
AddNode(lane) ==
    /\ lane \in Lanes
    /\ Len(nodeLanes) < MaxNodes
    /\ history' = PushUndo
    /\ nodeLanes' = Append(nodeLanes, lane)
    /\ UNCHANGED <<edges, bends>>

\* DiagramEditor::apply_edit(EditAction::MoveNode { node, to_lane })
MoveNode(node, toLane) ==
    /\ node \in 0..(Len(nodeLanes) - 1)
    /\ toLane \in Lanes
    /\ nodeLanes[node + 1] /= toLane
    /\ history' = PushUndo
    /\ nodeLanes' = [nodeLanes EXCEPT ![node + 1] = toLane]
    /\ bends' = RemoveIncident(bends, node)
    /\ UNCHANGED <<edges>>

\* DiagramEditor::apply_edit(EditAction::Connect { from, to })
Connect(from, to) ==
    /\ from \in 0..(Len(nodeLanes) - 1)
    /\ to \in 0..(Len(nodeLanes) - 1)
    /\ from /= to
    /\ ~SeqContains(edges, Pair(from, to))
    /\ history' = PushUndo
    /\ edges' = Append(edges, Pair(from, to))
    /\ UNCHANGED <<nodeLanes, bends>>

\* DiagramEditor::apply_edit(EditAction::Disconnect { from, to })
Disconnect(from, to) ==
    /\ SeqContains(edges, Pair(from, to))
    /\ history' = PushUndo
    /\ edges' = RemoveItem(edges, Pair(from, to))
    /\ bends' = RemoveItem(bends, Pair(from, to))
    /\ UNCHANGED <<nodeLanes>>

\* DiagramEditor::apply_edit(EditAction::PinBend { from, to })
PinBend(from, to) ==
    /\ SeqContains(edges, Pair(from, to))
    /\ ~SeqContains(bends, Pair(from, to))
    /\ history' = PushUndo
    /\ bends' = Append(bends, Pair(from, to))
    /\ UNCHANGED <<nodeLanes, edges>>

\* DiagramEditor::apply_edit(EditAction::ClearBend { from, to })
ClearBend(from, to) ==
    /\ SeqContains(bends, Pair(from, to))
    /\ history' = PushUndo
    /\ bends' = RemoveItem(bends, Pair(from, to))
    /\ UNCHANGED <<nodeLanes, edges>>

\* DiagramEditor::apply_edit(EditAction::Undo)
Undo ==
    /\ Len(history) > 0
    /\ LET prev == history[Len(history)] IN
       /\ nodeLanes' = prev.nodeLanes
       /\ edges' = prev.edges
       /\ bends' = prev.bends
       /\ history' = SubSeq(history, 1, Len(history) - 1)

Next ==
    \/ \E lane \in Lanes : AddNode(lane)
    \/ \E node \in Nodes, toLane \in Lanes : MoveNode(node, toLane)
    \/ \E from \in Nodes, to \in Nodes : Connect(from, to)
    \/ \E from \in Nodes, to \in Nodes : Disconnect(from, to)
    \/ \E from \in Nodes, to \in Nodes : PinBend(from, to)
    \/ \E from \in Nodes, to \in Nodes : ClearBend(from, to)
    \/ Undo

Spec == Init /\ [][Next]_vars

\* --- Invariants ---

SnapshotValid(s) ==
    /\ Len(s.nodeLanes) <= MaxNodes
    /\ \A i \in 1..Len(s.nodeLanes) : s.nodeLanes[i] \in Lanes
    /\ \A i \in 1..Len(s.edges) :
        /\ s.edges[i].from \in 0..(Len(s.nodeLanes) - 1)
        /\ s.edges[i].to \in 0..(Len(s.nodeLanes) - 1)
        /\ s.edges[i].from /= s.edges[i].to
    /\ \A i \in 1..Len(s.edges), j \in 1..Len(s.edges) :
        i /= j => s.edges[i] /= s.edges[j]
    /\ \A i \in 1..Len(s.bends) :
        SeqContains(s.edges, s.bends[i])

LaneBounds ==
    /\ Len(nodeLanes) <= MaxNodes
    /\ \A i \in 1..Len(nodeLanes) : nodeLanes[i] \in Lanes

NoSelfLoops ==
    \A i \in 1..Len(edges) : edges[i].from /= edges[i].to

NoDanglingEdges ==
    \A i \in 1..Len(edges) :
        /\ edges[i].from \in 0..(Len(nodeLanes) - 1)
        /\ edges[i].to \in 0..(Len(nodeLanes) - 1)

NoDuplicateEdges ==
    \A i \in 1..Len(edges), j \in 1..Len(edges) :
        i /= j => edges[i] /= edges[j]

NoOrphanBends ==
    \A i \in 1..Len(bends) : SeqContains(edges, bends[i])

BoundedUndo ==
    Len(history) <= MaxUndo

HistorySnapshotsValid ==
    \A i \in 1..Len(history) : SnapshotValid(history[i])
====
