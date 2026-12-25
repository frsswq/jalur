/**
 * Zero-dependency BPMN 2.0 XML -> jalur DiagramSpec converter and BPMNDI extractor.
 * Strips all input coordinates (`col: null`) so layout engines run fully unpinned.
 */

const FLOW_NODE_MAP = {
  startEvent: "Start",
  endEvent: "End",
  exclusiveGateway: "Decision",
  inclusiveGateway: "Decision",
  parallelGateway: "Decision",
  eventBasedGateway: "Decision",
  complexGateway: "Decision",
  manualTask: "ManualOperation",
  subProcess: "Subprocess",
  adHocSubProcess: "Subprocess",
  transaction: "Subprocess",
  callActivity: "Subprocess",
  task: "Process",
  userTask: "Process",
  serviceTask: "Process",
  scriptTask: "Process",
  sendTask: "Process",
  receiveTask: "Process",
  businessRuleTask: "Process",
  intermediateCatchEvent: "Process",
  intermediateThrowEvent: "Process",
  boundaryEvent: "Process",
  dataObjectReference: "Document",
  dataInput: "Document",
  dataOutput: "Document",
  dataStoreReference: "Database",
  textAnnotation: "Annotation",
};

function decodeXmlEntities(str) {
  if (!str || !str.includes("&")) return str;
  return str.replace(/&(#x[0-9a-fA-F]+|#[0-9]+|amp|lt|gt|quot|apos);/g, (_, ent) => {
    if (ent === "amp") return "&";
    if (ent === "lt") return "<";
    if (ent === "gt") return ">";
    if (ent === "quot") return '"';
    if (ent === "apos") return "'";
    if (ent.startsWith("#x")) return String.fromCodePoint(parseInt(ent.slice(2), 16));
    if (ent.startsWith("#")) return String.fromCodePoint(parseInt(ent.slice(1), 10));
    return `&${ent};`;
  });
}

function localName(rawTag) {
  const idx = rawTag.indexOf(":");
  return idx === -1 ? rawTag : rawTag.slice(idx + 1);
}

function cleanLabel(text, fallback = "") {
  if (!text) return fallback;
  const s = text.replace(/\s+/g, " ").trim();
  if (!s) return fallback;
  return s.length > 200 ? `${s.slice(0, 197)}...` : s;
}

/**
 * Lightweight, spec-tolerant XML DOM parser for BPMN 2.0 documents.
 * Handles XML declarations, comments, CDATA, namespaces, multi-line attributes,
 * and self-closing tags without external dependencies.
 */
export function parseXml(source) {
  const xml = source.replace(/^\uFEFF/, "");
  const root = { tag: "#root", attrs: {}, children: [], text: "" };
  const stack = [root];
  const len = xml.length;
  let i = 0;

  while (i < len) {
    const lt = xml.indexOf("<", i);
    if (lt === -1) {
      if (stack.length > 1) stack[stack.length - 1].text += decodeXmlEntities(xml.slice(i));
      break;
    }
    if (lt > i && stack.length > 1) {
      stack[stack.length - 1].text += decodeXmlEntities(xml.slice(i, lt));
    }

    // Comment <!-- ... -->
    if (xml.startsWith("<!--", lt)) {
      const end = xml.indexOf("-->", lt + 4);
      i = end === -1 ? len : end + 3;
      continue;
    }
    // CDATA <![CDATA[ ... ]]>
    if (xml.startsWith("<![CDATA[", lt)) {
      const end = xml.indexOf("]]>", lt + 9);
      if (end === -1) break;
      if (stack.length > 1) stack[stack.length - 1].text += xml.slice(lt + 9, end);
      i = end + 3;
      continue;
    }
    // Processing instruction <? ... ?> or DOCTYPE <! ... >
    if (xml.startsWith("<?", lt)) {
      const end = xml.indexOf("?>", lt + 2);
      i = end === -1 ? len : end + 2;
      continue;
    }
    if (xml.startsWith("<!", lt)) {
      const end = xml.indexOf(">", lt + 2);
      i = end === -1 ? len : end + 1;
      continue;
    }
    // Closing tag </...>
    if (xml.charCodeAt(lt + 1) === 47) {
      const end = xml.indexOf(">", lt + 2);
      if (end === -1) break;
      const closeTag = localName(xml.slice(lt + 2, end).trim());
      for (let s = stack.length - 1; s >= 1; s--) {
        if (stack[s].tag === closeTag) {
          stack.length = s;
          break;
        }
      }
      i = end + 1;
      continue;
    }

    // Opening tag <name attr="val" ... [/]>
    let p = lt + 1;
    while (p < len && !/[\s/>]/.test(xml[p])) p++;
    const tag = localName(xml.slice(lt + 1, p));
    const attrs = {};
    let selfClosing = false;

    while (p < len) {
      while (p < len && /\s/.test(xml[p])) p++;
      if (p >= len) break;
      if (xml[p] === ">") {
        p++;
        break;
      }
      if (xml[p] === "/" && xml[p + 1] === ">") {
        selfClosing = true;
        p += 2;
        break;
      }
      // Read attribute name
      const nameStart = p;
      while (p < len && !/[\s=/>]/.test(xml[p])) p++;
      const attrName = localName(xml.slice(nameStart, p));
      while (p < len && /\s/.test(xml[p])) p++;
      let attrVal = "";
      if (xml[p] === "=") {
        p++;
        while (p < len && /\s/.test(xml[p])) p++;
        const quote = xml[p];
        if (quote === '"' || quote === "'") {
          p++;
          const valStart = p;
          const valEnd = xml.indexOf(quote, p);
          if (valEnd === -1) {
            attrVal = decodeXmlEntities(xml.slice(valStart));
            p = len;
          } else {
            attrVal = decodeXmlEntities(xml.slice(valStart, valEnd));
            p = valEnd + 1;
          }
        } else {
          const valStart = p;
          while (p < len && !/[\s/>]/.test(xml[p])) p++;
          attrVal = decodeXmlEntities(xml.slice(valStart, p));
        }
      }
      if (attrName) attrs[attrName] = attrVal;
    }

    const node = { tag, attrs, children: [], text: "" };
    stack[stack.length - 1].children.push(node);
    if (!selfClosing) {
      stack.push(node);
    }
    i = p;
  }

  return root.children[0] ?? root;
}

function walkTree(node, fn) {
  fn(node);
  for (const child of node.children) {
    walkTree(child, fn);
  }
}

function extractDi(root, nodeIds, edgeIds) {
  const rects = [];
  const polylines = [];
  let isVertical = false;

  walkTree(root, (el) => {
    if (el.tag === "BPMNShape") {
      if (el.attrs.isHorizontal === "false") isVertical = true;
      const ref = el.attrs.bpmnElement ?? "";
      if (nodeIds.has(ref)) {
        const bounds = el.children.find((c) => c.tag === "Bounds");
        if (bounds) {
          rects.push({
            id: ref,
            x: Number(bounds.attrs.x ?? 0),
            y: Number(bounds.attrs.y ?? 0),
            w: Number(bounds.attrs.width ?? 0),
            h: Number(bounds.attrs.height ?? 0),
          });
        }
      }
    } else if (el.tag === "BPMNEdge") {
      const ref = el.attrs.bpmnElement ?? "";
      if (edgeIds.has(ref)) {
        const pts = [];
        for (const c of el.children) {
          if (c.tag === "waypoint") {
            pts.push({
              x: Number(c.attrs.x ?? 0),
              y: Number(c.attrs.y ?? 0),
            });
          }
        }
        if (pts.length >= 2) {
          polylines.push({ id: ref, points: pts });
        }
      }
    }
  });

  return { rects, polylines, isVertical };
}

function collectLanesRecursive(laneSet, prefix, lanesOut, nodeToLane, features) {
  for (const child of laneSet.children) {
    if (child.tag !== "lane") continue;
    const lid = child.attrs.id ?? `lane_${lanesOut.length}`;
    const lname = cleanLabel(child.attrs.name, lid);
    const fullTitle = prefix ? `${prefix}${lname}` : lname;

    const childLaneSets = child.children.filter((c) => c.tag === "childLaneSet");
    if (childLaneSets.length > 0) {
      features.add("nested_lanes");
      for (const cls of childLaneSets) {
        collectLanesRecursive(cls, `${fullTitle} / `, lanesOut, nodeToLane, features);
      }
      if (lanesOut.length > 0) {
        const fallbackIdx = lanesOut.length - 1;
        for (const c of child.children) {
          if (c.tag === "flowNodeRef") {
            const ref = c.text.trim();
            if (ref && !nodeToLane.has(ref)) nodeToLane.set(ref, fallbackIdx);
          }
        }
      }
    } else {
      const laneIdx = lanesOut.length;
      lanesOut.push({ id: lid, title: fullTitle });
      for (const c of child.children) {
        if (c.tag === "flowNodeRef") {
          const ref = c.text.trim();
          if (ref && !nodeToLane.has(ref)) nodeToLane.set(ref, laneIdx);
        }
      }
    }
  }
}

/**
 * Parses a BPMN 2.0 XML string into a `jalur` `DiagramSpec` (unpinned) plus feature
 * accounting and optional reference DI geometry.
 */
export function parseBpmnToSpec(xmlText, { name, corpus, snapshotXml = null }) {
  const root = parseXml(xmlText);
  if (root.tag !== "definitions") {
    throw new Error(`Expected <definitions> root element, got <${root.tag}>`);
  }

  const features = new Set();
  const processesById = new Map();
  const processesList = [];
  const collaborations = [];

  for (const child of root.children) {
    if (child.tag === "process") {
      const pid = child.attrs.id ?? `proc_${processesList.length}`;
      processesById.set(pid, child);
      processesList.push(child);
    } else if (child.tag === "collaboration") {
      collaborations.push(child);
    }
  }

  const orderedProcs = [];
  const allMessageFlows = [];
  const collabAnnotations = [];
  const collabAssociations = [];

  if (collaborations.length > 0) {
    const collab = collaborations[0];
    for (const child of collab.children) {
      if (child.tag === "participant") {
        const partId = child.attrs.id ?? "";
        const partName = cleanLabel(child.attrs.name, partId);
        const pref = child.attrs.processRef;
        if (pref && processesById.has(pref)) {
          orderedProcs.push({ poolId: partId, poolName: partName, proc: processesById.get(pref) });
        } else {
          features.add("black_box_pool");
        }
      } else if (child.tag === "messageFlow") {
        allMessageFlows.push(child);
      } else if (child.tag === "textAnnotation") {
        collabAnnotations.push(child);
      } else if (child.tag === "association") {
        collabAssociations.push(child);
      } else if (child.tag === "group") {
        features.add("group_artifact");
      }
    }
  }

  if (orderedProcs.length > 1) features.add("multi_pool");

  const seenPids = new Set(orderedProcs.map((p) => p.proc.attrs.id ?? ""));
  for (const proc of processesList) {
    const pid = proc.attrs.id ?? "";
    if (!seenPids.has(pid)) {
      orderedProcs.push({
        poolId: pid,
        poolName: cleanLabel(proc.attrs.name, pid || "Process"),
        proc,
      });
    }
  }

  const lanes = [];
  const nodeToLane = new Map();
  const nodes = [];
  const nodeIdToIdx = new Map();
  const rawEdges = [];
  const droppedEdges = {
    poolMessageFlow: 0,
    missingEndpoint: 0,
    selfLoop: 0,
    dataAssociation: 0,
  };

  for (const { poolId, poolName, proc } of orderedProcs) {
    const laneSets = proc.children.filter((c) => c.tag === "laneSet");
    const startLaneLen = lanes.length;
    if (laneSets.length > 0) {
      features.add("explicit_lanes");
      const prefix = orderedProcs.length > 1 && poolName ? `${poolName}: ` : "";
      for (const ls of laneSets) {
        collectLanesRecursive(ls, prefix, lanes, nodeToLane, features);
      }
    }
    if (lanes.length === startLaneLen) {
      lanes.push({ id: `lane_${poolId || lanes.length}`, title: poolName || "Process" });
    }
    const defaultLane = startLaneLen;

    for (const child of proc.children) {
      const kind = FLOW_NODE_MAP[child.tag];
      if (kind) {
        const nid = child.attrs.id ?? `node_${nodes.length}`;
        if (nodeIdToIdx.has(nid)) continue;

        let label;
        if (child.tag === "textAnnotation") {
          const textNode = child.children.find((c) => c.tag === "text");
          label = cleanLabel(textNode?.text, nid);
        } else {
          label = cleanLabel(child.attrs.name, nid);
        }

        if (child.tag === "boundaryEvent") {
          features.add("boundary_event");
          const attached = child.attrs.attachedToRef ?? "";
          if (attached) rawEdges.push({ id: `boundary_${nid}`, src: attached, dst: nid, label: "" });
        } else if (
          child.tag === "subProcess" ||
          child.tag === "adHocSubProcess" ||
          child.tag === "transaction"
        ) {
          if (child.children.some((sc) => Boolean(FLOW_NODE_MAP[sc.tag]))) {
            features.add("expanded_subprocess");
          }
        } else if (
          child.tag === "intermediateCatchEvent" ||
          child.tag === "intermediateThrowEvent"
        ) {
          features.add("intermediate_event");
        } else if (
          child.tag === "dataObjectReference" ||
          child.tag === "dataStoreReference"
        ) {
          features.add("data_artifact");
        }

        let laneIdx = nodeToLane.has(nid) ? nodeToLane.get(nid) : defaultLane;
        if (child.tag === "boundaryEvent" && !nodeToLane.has(nid)) {
          const attached = child.attrs.attachedToRef ?? "";
          if (nodeToLane.has(attached)) laneIdx = nodeToLane.get(attached);
        }

        nodeIdToIdx.set(nid, nodes.length);
        nodes.push({ id: nid, lane: laneIdx, kind, label, col: null });

        for (const sub of child.children) {
          if (sub.tag === "dataInputAssociation" || sub.tag === "dataOutputAssociation") {
            droppedEdges.dataAssociation++;
            features.add("data_association");
          }
        }
      } else if (child.tag === "sequenceFlow") {
        rawEdges.push({
          id: child.attrs.id ?? `sf_${rawEdges.length}`,
          src: child.attrs.sourceRef ?? "",
          dst: child.attrs.targetRef ?? "",
          label: cleanLabel(child.attrs.name, ""),
        });
      } else if (child.tag === "association") {
        rawEdges.push({
          id: child.attrs.id ?? `assoc_${rawEdges.length}`,
          src: child.attrs.sourceRef ?? "",
          dst: child.attrs.targetRef ?? "",
          label: "",
        });
      } else if (child.tag === "group") {
        features.add("group_artifact");
      }
    }
  }

  for (const ann of collabAnnotations) {
    const nid = ann.attrs.id ?? `ann_${nodes.length}`;
    if (!nodeIdToIdx.has(nid)) {
      const textNode = ann.children.find((c) => c.tag === "text");
      nodeIdToIdx.set(nid, nodes.length);
      nodes.push({ id: nid, lane: 0, kind: "Annotation", label: cleanLabel(textNode?.text, nid), col: null });
    }
  }
  for (const assoc of collabAssociations) {
    rawEdges.push({
      id: assoc.attrs.id ?? `cassoc_${rawEdges.length}`,
      src: assoc.attrs.sourceRef ?? "",
      dst: assoc.attrs.targetRef ?? "",
      label: "",
    });
  }

  for (const mf of allMessageFlows) {
    features.add("message_flow");
    const src = mf.attrs.sourceRef ?? "";
    const dst = mf.attrs.targetRef ?? "";
    if (nodeIdToIdx.has(src) && nodeIdToIdx.has(dst)) {
      rawEdges.push({
        id: mf.attrs.id ?? `mf_${rawEdges.length}`,
        src,
        dst,
        label: cleanLabel(mf.attrs.name, ""),
      });
    } else {
      droppedEdges.poolMessageFlow++;
    }
  }

  if (lanes.length === 0) {
    lanes.push({ id: "lane_default", title: "Process" });
  }

  const edges = [];
  const mappedEdgeIds = new Set();
  for (const re of rawEdges) {
    if (!nodeIdToIdx.has(re.src) || !nodeIdToIdx.has(re.dst)) {
      droppedEdges.missingEndpoint++;
      continue;
    }
    if (re.src === re.dst) {
      droppedEdges.selfLoop++;
      features.add("self_loop");
      continue;
    }
    edges.push({
      id: re.id,
      from: nodeIdToIdx.get(re.src),
      to: nodeIdToIdx.get(re.dst),
      label: re.label,
    });
    mappedEdgeIds.add(re.id);
  }

  const mappedNodeIds = new Set(nodeIdToIdx.keys());
  const inputDi = extractDi(root, mappedNodeIds, mappedEdgeIds);
  const refRoot = snapshotXml ? parseXml(snapshotXml) : root;
  const refDi = extractDi(refRoot, mappedNodeIds, mappedEdgeIds);
  const direction = inputDi.isVertical ? "Vertical" : "Horizontal";

  return {
    corpus,
    name,
    laneCount: lanes.length,
    nodeCount: nodes.length,
    edgeCount: edges.length,
    direction,
    features: [...features].sort(),
    droppedEdges,
    refSource: snapshotXml ? "bpmn_auto_layout_snapshot" : "input_di",
    refDi,
    spec: {
      title: name.slice(0, 200),
      direction,
      crossing_style: "IsoStraight",
      lanes,
      nodes,
      edges,
    },
  };
}
