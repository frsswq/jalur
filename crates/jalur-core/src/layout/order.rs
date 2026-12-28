//! Within-cell node ordering, virtual long-edge crossing reduction, adjacent-transpose
//! refinement, and PAVA isotonic track alignment.

use crate::layout::rank::sorted_valid_edges;
use crate::types::{DiagramSpec, NodeKind};

/// Builds a flat undirected adjacency list from parallel endpoint vectors `(us, vs)`.
fn build_undirected_adj(vn: usize, us: &[usize], vs: &[usize]) -> (Vec<i64>, Vec<i64>, Vec<usize>) {
    let em = us.len();
    let mut head = vec![-1i64; vn];
    let mut next = vec![-1i64; em * 2];
    let mut to = vec![0usize; em * 2];
    for i in 0..em {
        let u = us[i];
        let v = vs[i];
        let e0 = i * 2;
        to[e0] = v;
        next[e0] = head[u];
        head[u] = e0 as i64;
        let e1 = e0 + 1;
        to[e1] = u;
        next[e1] = head[v];
        head[v] = e1 as i64;
    }
    (head, next, to)
}

/// Counts directed crossing inversions for adjacent nodes `(u, v)` in a cell
/// against neighbors in columns strictly to one side (`look_left` = `< col`, else `> col`).
fn pair_side_crossings(
    u: usize,
    v: usize,
    col: usize,
    look_left: bool,
    adj_head: &[i64],
    adj_next: &[i64],
    adj_to: &[usize],
    v_cols: &[usize],
    y_pos: &[i64],
) -> (u64, u64) {
    let mut uv_cross = 0u64;
    let mut vu_cross = 0u64;
    let mut cu = adj_head[u];
    while cu >= 0 {
        let eu = cu as usize;
        cu = adj_next[eu];
        let a = adj_to[eu];
        let a_ok = if look_left {
            v_cols[a] < col
        } else {
            v_cols[a] > col
        };
        if !a_ok {
            continue;
        }
        let ya = y_pos[a];

        let mut cv = adj_head[v];
        while cv >= 0 {
            let ev = cv as usize;
            cv = adj_next[ev];
            let b = adj_to[ev];
            let b_ok = if look_left {
                v_cols[b] < col
            } else {
                v_cols[b] > col
            };
            if !b_ok {
                continue;
            }
            let yb = y_pos[b];
            if ya > yb {
                uv_cross += 1;
            } else if ya < yb {
                vu_cross += 1;
            }
        }
    }
    (uv_cross, vu_cross)
}

/// Evaluates total `(crossings, vertical_displacement)` across all cells for the current `y_pos`.
fn evaluate_slot_order(
    lane_count: usize,
    col_count: usize,
    cell_offsets: &[usize],
    cell_members: &[usize],
    adj_head: &[i64],
    adj_next: &[i64],
    adj_to: &[usize],
    v_cols: &[usize],
    v_lanes: &[usize],
    y_pos: &[i64],
) -> (u64, i64) {
    let mut crossings = 0u64;
    let mut disp = 0i64;
    for lane in 0..lane_count {
        for col in 0..col_count {
            let ci = lane * col_count + col;
            let start = cell_offsets[ci];
            let len = cell_offsets[ci + 1] - start;

            for k in 0..len {
                let u = cell_members[start + k];
                let mut cu = adj_head[u];
                while cu >= 0 {
                    let eu = cu as usize;
                    cu = adj_next[eu];
                    let a = adj_to[eu];
                    if v_cols[a] > col && v_lanes[a] == lane {
                        disp += (y_pos[u] - y_pos[a]).abs();
                    }
                }
            }

            if len <= 1 {
                continue;
            }
            for i in 0..len {
                let u = cell_members[start + i];
                for j in (i + 1)..len {
                    let v = cell_members[start + j];
                    crossings += pair_side_crossings(
                        u, v, col, false, adj_head, adj_next, adj_to, v_cols, y_pos,
                    )
                    .0 + pair_side_crossings(
                        u, v, col, true, adj_head, adj_next, adj_to, v_cols, y_pos,
                    )
                    .0;
                }
            }
        }
    }
    (crossings, disp)
}

/// Solves strictly-increasing integer track alignment `0 <= t[0] < ... < t[len-1] <= max_track`
/// minimizing squared distance to `want_scaled[k]` (in 1/100 track units) via Pool-Adjacent-Violators.
fn project_strict_tracks(want_scaled: &[i64], max_track: u64) -> Vec<u64> {
    let len = want_scaled.len();
    if len == 0 {
        return Vec::new();
    }
    let max_z = if max_track + 1 >= len as u64 {
        (max_track + 1 - len as u64) as i64
    } else {
        0
    };

    let mut blk_sum = Vec::with_capacity(len);
    let mut blk_cnt = Vec::with_capacity(len);
    for (k, &w) in want_scaled.iter().enumerate() {
        blk_sum.push(w - (k as i64) * 100);
        blk_cnt.push(1i64);
        while blk_sum.len() >= 2 {
            let last = blk_sum.len() - 1;
            let prev = last - 1;
            if blk_sum[prev] * blk_cnt[last] > blk_sum[last] * blk_cnt[prev] {
                blk_sum[prev] += blk_sum[last];
                blk_cnt[prev] += blk_cnt[last];
                blk_sum.pop();
                blk_cnt.pop();
            } else {
                break;
            }
        }
    }

    let mut out = Vec::with_capacity(len);
    let mut k_idx = 0i64;
    for b in 0..blk_sum.len() {
        let s = blk_sum[b];
        let c = blk_cnt[b];
        let denom = c * 100;
        let z_val = if s <= 0 { 0 } else { (s + denom / 2) / denom };
        let z_clamped = z_val.clamp(0, max_z);
        for _ in 0..(c as usize) {
            out.push((z_clamped + k_idx) as u64);
            k_idx += 1;
        }
    }
    out
}

/// Reorders nodes sharing the same `(lane, col)` cell using virtual long-edge dummies,
/// directional Sugiyama barycenter sweeps, exact adjacent-pair transpose refinement,
/// best-snapshot retention, and PAVA within-lane track alignment to minimize crossings and bends.
pub(crate) fn optimize_cell_slots(
    spec: &DiagramSpec,
    cols: &[u64],
    lane_count: usize,
    col_count: usize,
    lane_max_slots: &[u64],
    node_slots: &mut [u64],
) {
    let n = spec.nodes.len();
    let m = spec.edges.len();
    let total_cells = lane_count * col_count;

    let mut v_lanes = Vec::with_capacity(n + 64);
    let mut v_cols = Vec::with_capacity(n + 64);
    let mut v_is_ann = Vec::with_capacity(n + 64);
    for (i, nd) in spec.nodes.iter().enumerate() {
        v_lanes.push((nd.lane as usize).min(lane_count - 1));
        v_cols.push(cols[i] as usize);
        v_is_ann.push(nd.kind == NodeKind::Annotation);
    }

    let sorted_edges = sorted_valid_edges(spec);
    let mut ord_u = Vec::with_capacity(m * 2);
    let mut ord_v = Vec::with_capacity(m * 2);
    let mut real_u = Vec::with_capacity(m);
    let mut real_v = Vec::with_capacity(m);
    let dummy_budget = 4_096usize;
    let mut dummies_used = 0usize;

    for ei in sorted_edges {
        let e = &spec.edges[ei];
        let from = e.from as usize;
        let to = e.to as usize;
        real_u.push(from);
        real_v.push(to);
        let lf = v_lanes[from];
        let lt = v_lanes[to];
        let cf = cols[from] as usize;
        let ct = cols[to] as usize;
        if lf == lt
            && ct > cf + 1
            && (ct - cf - 1) <= 16
            && dummies_used + (ct - cf - 1) <= dummy_budget
        {
            let mut prev = from;
            for c in (cf + 1)..ct {
                let d_id = v_lanes.len();
                v_lanes.push(lf);
                v_cols.push(c);
                v_is_ann.push(false);
                dummies_used += 1;
                ord_u.push(prev);
                ord_v.push(d_id);
                prev = d_id;
            }
            ord_u.push(prev);
            ord_v.push(to);
        } else {
            ord_u.push(from);
            ord_v.push(to);
        }
    }

    let vn = v_lanes.len();
    let mut v_cell_counts = vec![0usize; total_cells];
    let mut max_cell_v = 0usize;
    for u in 0..vn {
        let ci = v_lanes[u] * col_count + v_cols[u];
        v_cell_counts[ci] += 1;
        max_cell_v = max_cell_v.max(v_cell_counts[ci]);
    }

    let mut cell_offsets = vec![0usize; total_cells + 1];
    let mut running = 0usize;
    for ci in 0..total_cells {
        cell_offsets[ci] = running;
        running += v_cell_counts[ci];
    }
    cell_offsets[total_cells] = running;

    // Populate cells placing primary flow nodes first, then dummies, then annotations.
    let mut cell_cursor = cell_offsets.clone();
    let mut cell_members = vec![0usize; vn];
    for u in 0..n {
        if !v_is_ann[u] {
            let ci = v_lanes[u] * col_count + v_cols[u];
            cell_members[cell_cursor[ci]] = u;
            cell_cursor[ci] += 1;
        }
    }
    for u in n..vn {
        let ci = v_lanes[u] * col_count + v_cols[u];
        cell_members[cell_cursor[ci]] = u;
        cell_cursor[ci] += 1;
    }
    for u in 0..n {
        if v_is_ann[u] {
            let ci = v_lanes[u] * col_count + v_cols[u];
            cell_members[cell_cursor[ci]] = u;
            cell_cursor[ci] += 1;
        }
    }

    let mut best_members = cell_members.clone();
    if max_cell_v > 1 {
        let (adj_head, adj_next, adj_to) = build_undirected_adj(vn, &ord_u, &ord_v);

        let mut lane_y_base = vec![0i64; lane_count];
        let mut y_cursor = 0i64;
        for l in 0..lane_count {
            let mut mx = lane_max_slots[l] as usize;
            for c in 0..col_count {
                mx = mx.max(v_cell_counts[l * col_count + c]);
            }
            lane_y_base[l] = y_cursor;
            y_cursor += (mx as i64 + 2) * 1_000;
        }

        let mut y_pos = vec![0i64; vn];
        for (l, &y_base) in lane_y_base.iter().enumerate() {
            for c in 0..col_count {
                let ci = l * col_count + c;
                let start = cell_offsets[ci];
                for k in 0..(cell_offsets[ci + 1] - start) {
                    y_pos[cell_members[start + k]] = y_base + (k as i64) * 1_000;
                }
            }
        }

        let (mut best_cross, mut best_disp) = evaluate_slot_order(
            lane_count,
            col_count,
            &cell_offsets,
            &cell_members,
            &adj_head,
            &adj_next,
            &adj_to,
            &v_cols,
            &v_lanes,
            &y_pos,
        );

        for pass in 0..8usize {
            let forward = (pass % 2) == 0;
            for step in 0..col_count {
                let col = if forward { step } else { col_count - 1 - step };
                for (lane, &y_base) in lane_y_base.iter().enumerate() {
                    let ci = lane * col_count + col;
                    let start = cell_offsets[ci];
                    let len = cell_offsets[ci + 1] - start;
                    if len <= 1 {
                        continue;
                    }

                    let mut scores = Vec::with_capacity(len);
                    for k in 0..len {
                        let u = cell_members[start + k];
                        let mut prim_sum = 0i64;
                        let mut prim_w = 0i64;
                        let mut fall_sum = 0i64;
                        let mut fall_w = 0i64;
                        let mut cur = adj_head[u];
                        while cur >= 0 {
                            let ei = cur as usize;
                            cur = adj_next[ei];
                            let nb = adj_to[ei];
                            let nb_col = v_cols[nb];
                            let same_l = v_lanes[nb] == lane;
                            let is_prim = if forward { nb_col < col } else { nb_col > col };
                            if is_prim {
                                let adj_c = if forward {
                                    nb_col + 1 == col
                                } else {
                                    col + 1 == nb_col
                                };
                                let w = if same_l && adj_c {
                                    4
                                } else if same_l || adj_c {
                                    2
                                } else {
                                    1
                                };
                                prim_sum += y_pos[nb] * w;
                                prim_w += w;
                            } else if nb_col != col {
                                let w = if same_l { 2 } else { 1 };
                                fall_sum += y_pos[nb] * w;
                                fall_w += w;
                            }
                        }
                        if prim_w > 0 {
                            scores.push((prim_sum * 1_000) / prim_w);
                        } else if fall_w > 0 {
                            scores.push((fall_sum * 1_000) / fall_w);
                        } else {
                            scores.push(y_pos[u] * 1_000);
                        }
                    }

                    for k in 1..len {
                        let key_u = cell_members[start + k];
                        let key_s = scores[k];
                        let key_ann = v_is_ann[key_u];
                        let mut pos = k;
                        while pos > 0 {
                            let prev_u = cell_members[start + pos - 1];
                            let prev_s = scores[pos - 1];
                            let prev_ann = v_is_ann[prev_u];
                            let less = key_s < prev_s
                                || (key_s == prev_s && !key_ann && prev_ann)
                                || (key_s == prev_s && key_ann == prev_ann && key_u < prev_u);
                            if less {
                                cell_members[start + pos] = prev_u;
                                scores[pos] = prev_s;
                                pos -= 1;
                            } else {
                                break;
                            }
                        }
                        cell_members[start + pos] = key_u;
                        scores[pos] = key_s;
                    }

                    for k in 0..len {
                        y_pos[cell_members[start + k]] = y_base + (k as i64) * 1_000;
                    }
                }
            }

            // Exact adjacent-pair transpose refinement inside every multi-vertex cell.
            for _ in 0..2 {
                let mut swapped_any = false;
                for col in 0..col_count {
                    for lane in 0..lane_count {
                        let ci = lane * col_count + col;
                        let start = cell_offsets[ci];
                        let len = cell_offsets[ci + 1] - start;
                        if len <= 1 {
                            continue;
                        }
                        for k in 0..(len - 1) {
                            let u = cell_members[start + k];
                            let v = cell_members[start + k + 1];
                            let l_cr = pair_side_crossings(
                                u, v, col, true, &adj_head, &adj_next, &adj_to, &v_cols, &y_pos,
                            );
                            let r_cr = pair_side_crossings(
                                u, v, col, false, &adj_head, &adj_next, &adj_to, &v_cols, &y_pos,
                            );
                            if l_cr.1 + r_cr.1 < l_cr.0 + r_cr.0 {
                                cell_members[start + k] = v;
                                cell_members[start + k + 1] = u;
                                y_pos.swap(u, v);
                                swapped_any = true;
                            }
                        }
                    }
                }
                if !swapped_any {
                    break;
                }
            }

            let cur_eval = evaluate_slot_order(
                lane_count,
                col_count,
                &cell_offsets,
                &cell_members,
                &adj_head,
                &adj_next,
                &adj_to,
                &v_cols,
                &v_lanes,
                &y_pos,
            );
            if cur_eval.0 < best_cross || (cur_eval.0 == best_cross && cur_eval.1 < best_disp) {
                best_cross = cur_eval.0;
                best_disp = cur_eval.1;
                best_members.clone_from(&cell_members);
            }
            if best_cross == 0 && pass >= 1 {
                break;
            }
        }
    }

    // Extract ordered real nodes per `(lane, col)` cell and initialize tracks from `best_members`.
    let mut real_offsets = vec![0usize; total_cells + 1];
    let mut real_members = Vec::with_capacity(n);
    let mut has_multi_track_lane = false;
    for (l, &raw_max_s) in lane_max_slots.iter().enumerate() {
        let max_s = raw_max_s as usize;
        if max_s > 1 {
            has_multi_track_lane = true;
        }
        for c in 0..col_count {
            let ci = l * col_count + c;
            real_offsets[ci] = real_members.len();
            let start = cell_offsets[ci];
            let cell_vlen = cell_offsets[ci + 1] - start;
            let use_dummy_gaps = cell_vlen <= max_s;
            let mut dense_k = 0u64;
            for k in 0..cell_vlen {
                let u = best_members[start + k];
                if u < n {
                    real_members.push(u);
                    node_slots[u] = if use_dummy_gaps { k as u64 } else { dense_k };
                    dense_k += 1;
                }
            }
        }
    }
    real_offsets[total_cells] = real_members.len();
    if !has_multi_track_lane {
        return;
    }

    // Align real nodes onto existing tracks `0 .. lane_max_slots[l] - 1` using PAVA.
    let (r_head, r_next, r_to) = build_undirected_adj(n, &real_u, &real_v);
    for pass in 0..4usize {
        let forward = (pass % 2) == 0;
        for step in 0..col_count {
            let col = if forward { step } else { col_count - 1 - step };
            for (lane, &s_cnt) in lane_max_slots.iter().enumerate() {
                if s_cnt <= 1 {
                    continue;
                }
                let ci = lane * col_count + col;
                let start = real_offsets[ci];
                let len = real_offsets[ci + 1] - start;
                if len == 0 || (len as u64) >= s_cnt {
                    continue;
                }

                let mut want = Vec::with_capacity(len);
                for k in 0..len {
                    let u = real_members[start + k];
                    let u_is_ann = v_is_ann[u];
                    let mut sum = 0i64;
                    let mut w_tot = 0i64;
                    let mut cross_above = 0i64;
                    let mut cross_below = 0i64;

                    let mut cur = r_head[u];
                    while cur >= 0 {
                        let ei = cur as usize;
                        cur = r_next[ei];
                        let nb = r_to[ei];
                        match v_lanes[nb].cmp(&lane) {
                            std::cmp::Ordering::Equal => {
                                let nb_c = v_cols[nb];
                                if nb_c == col || (!u_is_ann && v_is_ann[nb]) {
                                    continue;
                                }
                                let is_prim = if forward { nb_c < col } else { nb_c > col };
                                let adj_c = if nb_c < col {
                                    nb_c + 1 == col
                                } else {
                                    col + 1 == nb_c
                                };
                                let w = if is_prim && adj_c {
                                    6
                                } else if adj_c {
                                    3
                                } else if is_prim {
                                    2
                                } else {
                                    1
                                };
                                sum += (node_slots[nb] as i64) * 100 * w;
                                w_tot += w;
                            }
                            std::cmp::Ordering::Less => {
                                cross_above += 1;
                            }
                            std::cmp::Ordering::Greater => {
                                cross_below += 1;
                            }
                        }
                    }

                    if w_tot > 0 {
                        want.push(sum / w_tot);
                    } else if cross_above > cross_below {
                        want.push(0);
                    } else if cross_below > cross_above {
                        want.push((s_cnt - 1) as i64 * 100);
                    } else {
                        want.push(node_slots[u] as i64 * 100);
                    }
                }

                let aligned = project_strict_tracks(&want, s_cnt - 1);
                for k in 0..len {
                    node_slots[real_members[start + k]] = aligned[k];
                }
            }
        }
    }
}
