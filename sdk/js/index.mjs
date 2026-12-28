/**
 * Structured error thrown when `jalur` rejects a diagram specification or payload.
 */
export class JalurError extends Error {
  /**
   * @param {string} message
   * @param {string} code
   * @param {Array<{code: string, severity: "Error" | "Warning", message: string}>} issues
   */
  constructor(message, code = "jalur_error", issues = []) {
    super(message);
    this.name = "JalurError";
    this.code = code;
    this.issues = issues;
  }
}

async function resolveWasmModule(source) {
  if (source instanceof WebAssembly.Module) {
    return source;
  }
  if (source instanceof ArrayBuffer) {
    return WebAssembly.compile(new Uint8Array(source));
  }
  if (ArrayBuffer.isView(source)) {
    return WebAssembly.compile(source);
  }
  if (typeof source === "string" || source instanceof URL) {
    if (typeof process !== "undefined" && (process.versions?.node || process.versions?.bun)) {
      const fs = await import("node:fs");
      const bytes = fs.readFileSync(source);
      return WebAssembly.compile(bytes);
    }
    const resp = await fetch(source);
    if (!resp.ok) {
      throw new JalurError(`Failed to fetch jalur.wasm (${resp.status})`, "wasm_fetch_failed");
    }
    return WebAssembly.compile(await resp.arrayBuffer());
  }
  throw new JalurError("Unsupported jalur.wasm source type", "invalid_wasm_source");
}

/**
 * Loads and instantiates a compiled `jalur.wasm` module.
 *
 * @param {string | URL | ArrayBuffer | ArrayBufferView | WebAssembly.Module} source
 */
export async function loadJalur(source) {
  const mod = await resolveWasmModule(source);
  const imports = WebAssembly.Module.imports(mod);
  const importObj = {};
  for (const imp of imports) {
    if (!importObj[imp.module]) importObj[imp.module] = {};
    if (imp.kind === "function") {
      importObj[imp.module][imp.name] = () => 0;
    }
  }

  const instance = await WebAssembly.instantiate(mod, importObj);
  const e = instance.exports;
  if (typeof e.__wasm_call_ctors === "function") {
    e.__wasm_call_ctors();
  }
  if (!e.memory || typeof e.jalur_alloc !== "function" || typeof e.jalur_free !== "function") {
    throw new JalurError("Invalid jalur.wasm: missing memory or allocator exports", "invalid_wasm_exports");
  }

  const encoder = new TextEncoder();
  const decoder = new TextDecoder();

  function encodeInput(specOrJson) {
    const raw = typeof specOrJson === "string" ? specOrJson : JSON.stringify(specOrJson);
    return encoder.encode(raw);
  }

  function invokeBuffer(fn, inputBytes) {
    const inPtr = inputBytes.length > 0 ? e.jalur_alloc(inputBytes.length, 16) >>> 0 : 0;
    if (inputBytes.length > 0) {
      new Uint8Array(e.memory.buffer, inPtr, inputBytes.length).set(inputBytes);
    }

    let outCap = Math.max(4096, inputBytes.length * 16);
    let outPtr = e.jalur_alloc(outCap, 16) >>> 0;
    try {
      let res = fn(inPtr, inputBytes.length, outPtr, outCap);
      if (res < -1) {
        e.jalur_free(outPtr, outCap, 16);
        outCap = -res;
        outPtr = e.jalur_alloc(outCap, 16) >>> 0;
        res = fn(inPtr, inputBytes.length, outPtr, outCap);
      }
      if (res < 0) {
        return null;
      }
      return decoder.decode(new Uint8Array(e.memory.buffer, outPtr, res));
    } finally {
      if (inputBytes.length > 0) {
        e.jalur_free(inPtr, inputBytes.length, 16);
      }
      e.jalur_free(outPtr, outCap, 16);
    }
  }

  function checkRaw(inputBytes) {
    const text = invokeBuffer(e.jalur_check_json, inputBytes);
    if (text === null) {
      throw new JalurError("jalur_check_json failed unexpectedly", "check_failed");
    }
    return JSON.parse(text);
  }

  function throwDiagnosedError(inputBytes, opName) {
    const report = checkRaw(inputBytes);
    const first = report.issues?.[0];
    const code = first?.code ?? "invalid_input";
    const msg = first?.message ?? `${opName} rejected the input diagram`;
    throw new JalurError(msg, code, report.issues ?? []);
  }

  return {
    abiVersion: e.jalur_abi_version(),

    check(specOrJson) {
      return checkRaw(encodeInput(specOrJson));
    },

    layout(specOrJson) {
      const inputBytes = encodeInput(specOrJson);
      const text = invokeBuffer(e.jalur_layout_json, inputBytes);
      if (text === null) {
        throwDiagnosedError(inputBytes, "layout");
      }
      return JSON.parse(text);
    },

    renderSvg(specOrJson) {
      const inputBytes = encodeInput(specOrJson);
      const text = invokeBuffer(e.jalur_render_svg, inputBytes);
      if (text === null) {
        throwDiagnosedError(inputBytes, "renderSvg");
      }
      return text;
    },
  };
}
