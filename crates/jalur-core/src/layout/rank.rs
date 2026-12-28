//! Cycle-safe topological column ranking and span tightening for swimlane nodes.

use crate::types::{DiagramSpec, NodeKind};

/// Returns indices of valid non-self-loop edges sorted canonically by `(from, to, idx)`
/// so layout is 100% invariant to input edge order.
pub(crate) fn sorted_valid_edges(spec: &DiagramSpec) -> Vec<usize> {
    let n = spec.nodes.len();
    let mut out: Vec<usize> = spec
        .edges
        .iter()
        .enumerate()
        .filter_map(|(i, e)| {
            let from = e.from as usize;
            let to = e.to as usize;
            (from < n && to < n && from != to).then_some(i)
        })
        .collect();
    out.sort_by_key(|&idx| {
        let e = &spec.edges[idx];
        (e.from, e.to, idx)
    });
    out
}

/// Computes deterministic column ranks for all nodes in `spec`.
/// Breaks cycles with iterative 3-color DFS from Start/source roots, computes longest-path
/// topological ranks on the resulting DAG, and tightens unpinned edge spans without expanding
/// `max_col`.
pub fn assign_columns(spec: &DiagramSpec) -> Vec<u64> {
    let n = spec.nodes.len();
    let m = spec.edges.len();
    let mut cols = vec![0u64; n];
    let mut pinned = vec![false; n];

    for (i, nd) in spec.nodes.iter().enumerate() {
        if let Some(c) = nd.col {
            cols[i] = c;
            pinned[i] = true;
        }
    }
    if n == 0 || m == 0 {
        return cols;
    }

    let valid_edges = sorted_valid_edges(spec);
    let mut raw_in = vec![0u64; n];
    let mut head = vec![-1i64; n];
    let mut next_adj = vec![-1i64; m];
    for &ei in valid_edges.iter().rev() {
        let e = &spec.edges[ei];
        let from = e.from as usize;
        let to = e.to as usize;
        raw_in[to] += 1;
        next_adj[ei] = head[from];
        head[from] = ei as i64;
    }

    // Build deterministic DFS root priority: Start -> zero-in flow -> pinned (by col) -> rest.
    let mut roots = Vec::with_capacity(n);
    let mut queued_root = vec![false; n];
    for (i, nd) in spec.nodes.iter().enumerate() {
        if nd.kind == NodeKind::Start {
            roots.push(i);
            queued_root[i] = true;
        }
    }
    for (i, nd) in spec.nodes.iter().enumerate() {
        if !queued_root[i] && raw_in[i] == 0 && nd.kind != NodeKind::Annotation {
            roots.push(i);
            queued_root[i] = true;
        }
    }
    let mut pinned_roots = Vec::new();
    for i in 0..n {
        if !queued_root[i] && pinned[i] {
            pinned_roots.push(i);
            queued_root[i] = true;
        }
    }
    pinned_roots.sort_by_key(|&idx| (cols[idx], idx));
    roots.extend(pinned_roots);
    for (i, queued) in queued_root.iter_mut().enumerate() {
        if !*queued {
            roots.push(i);
            *queued = true;
        }
    }

    // Iterative 3-color DFS (0 = unvisited, 1 = active on stack, 2 = finished) to mark back-edges.
    let mut color = vec![0u8; n];
    let mut is_back = vec![false; m];
    let mut stack_node = Vec::with_capacity(n);
    let mut stack_edge = Vec::with_capacity(n);

    for root in roots {
        if color[root] != 0 {
            continue;
        }
        color[root] = 1;
        stack_node.push(root);
        stack_edge.push(head[root]);

        while !stack_node.is_empty() {
            let top = stack_node.len() - 1;
            let ei = stack_edge[top];
            if ei < 0 {
                color[stack_node[top]] = 2;
                stack_node.pop();
                stack_edge.pop();
            } else {
                let e_idx = ei as usize;
                stack_edge[top] = next_adj[e_idx];
                let u = stack_node[top];
                let v = spec.edges[e_idx].to as usize;
                if (pinned[u] && pinned[v] && cols[v] <= cols[u]) || color[v] == 1 {
                    is_back[e_idx] = true;
                } else if color[v] == 0 {
                    color[v] = 1;
                    stack_node.push(v);
                    stack_edge.push(head[v]);
                }
            }
        }
    }

    // Kahn topological longest-path ranking on the guaranteed-acyclic forward DAG.
    let mut dag_in = vec![0u64; n];
    let mut in_head = vec![-1i64; n];
    let mut in_next = vec![-1i64; m];
    for (i, e) in spec.edges.iter().enumerate() {
        let from = e.from as usize;
        let to = e.to as usize;
        if from < n && to < n && from != to && !is_back[i] {
            dag_in[to] += 1;
            in_next[i] = in_head[to];
            in_head[to] = i as i64;
        }
    }

    let mut queue: Vec<usize> = (0..n).filter(|&i| dag_in[i] == 0).collect();
    let mut q_head = 0usize;
    while q_head < queue.len() {
        let u = queue[q_head];
        q_head += 1;
        let mut cur = head[u];
        while cur >= 0 {
            let e_idx = cur as usize;
            cur = next_adj[e_idx];
            if is_back[e_idx] {
                continue;
            }
            let v = spec.edges[e_idx].to as usize;
            if !pinned[v] && cols[u] + 1 > cols[v] {
                cols[v] = cols[u] + 1;
            }
            dag_in[v] -= 1;
            if dag_in[v] == 0 {
                queue.push(v);
            }
        }
    }

    // Tighten edge spans on the forward DAG for unpinned nodes without violating
    // `cols[v] >= cols[u] + 1` or expanding `max_col`.
    let max_col = cols.iter().copied().max().unwrap_or(0);
    let col_count = (max_col as usize) + 1;
    let lane_count = spec.lanes.len().max(1);
    let mut node_lanes = vec![0usize; n];
    let mut cell_load = vec![0u64; lane_count * col_count];
    for i in 0..n {
        let l = (spec.nodes[i].lane as usize).min(lane_count - 1);
        node_lanes[i] = l;
        cell_load[l * col_count + cols[i] as usize] += 1;
    }

    let topo_len = queue.len();
    for sweep in 0..2 {
        let rev = sweep == 0;
        for step in 0..topo_len {
            let u = if rev {
                queue[topo_len - 1 - step]
            } else {
                queue[step]
            };
            if pinned[u] {
                continue;
            }

            let mut has_pred = false;
            let mut lo = 0u64;
            let mut cur_in = in_head[u];
            while cur_in >= 0 {
                let ei = cur_in as usize;
                cur_in = in_next[ei];
                let req = cols[spec.edges[ei].from as usize] + 1;
                if !has_pred || req > lo {
                    lo = req;
                    has_pred = true;
                }
            }

            let mut has_succ = false;
            let mut hi = max_col;
            let mut cur_out = head[u];
            while cur_out >= 0 {
                let ei = cur_out as usize;
                cur_out = next_adj[ei];
                if is_back[ei] {
                    continue;
                }
                let sc = cols[spec.edges[ei].to as usize];
                let lim = sc.saturating_sub(1);
                if !has_succ || lim < hi {
                    hi = lim;
                    has_succ = true;
                }
            }

            let c_end = hi.min(max_col);
            if !has_succ || lo > c_end {
                continue;
            }

            let old_c = cols[u];
            let ul = node_lanes[u];
            let mut best_c = old_c;
            if lo == c_end {
                best_c = lo;
            } else {
                let mut best_score = 1_000_000_000_000i64;
                for c in lo..=c_end {
                    let mut span = 0i64;
                    let mut ci_in = in_head[u];
                    while ci_in >= 0 {
                        let ei = ci_in as usize;
                        ci_in = in_next[ei];
                        let pred = spec.edges[ei].from as usize;
                        let weight = if node_lanes[pred] == ul { 10 } else { 8 };
                        span += (c as i64 - cols[pred] as i64).abs() * weight;
                    }
                    let mut ci_out = head[u];
                    while ci_out >= 0 {
                        let ei = ci_out as usize;
                        ci_out = next_adj[ei];
                        if is_back[ei] {
                            continue;
                        }
                        let succ = spec.edges[ei].to as usize;
                        let weight = if node_lanes[succ] == ul { 10 } else { 8 };
                        span += (cols[succ] as i64 - c as i64).abs() * weight;
                    }
                    let load_raw = cell_load[ul * col_count + c as usize];
                    let other_load = if c == old_c && load_raw > 0 {
                        load_raw - 1
                    } else {
                        load_raw
                    };
                    let score = span + (other_load as i64) * 3;
                    if score < best_score || (score == best_score && !has_pred && c > best_c) {
                        best_score = score;
                        best_c = c;
                    }
                }
            }

            if best_c != old_c {
                let old_slot = ul * col_count + old_c as usize;
                cell_load[old_slot] = cell_load[old_slot].saturating_sub(1);
                cell_load[ul * col_count + best_c as usize] += 1;
                cols[u] = best_c;
            }
        }
    }

    cols
}
