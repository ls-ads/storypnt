import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

const wasm = await WebAssembly.compile(await readFile(process.argv[2]));
assert.deepEqual(WebAssembly.Module.imports(wasm), []);
const { clear, push, run, get } = (await WebAssembly.instantiate(wasm)).exports;
const encode = new TextEncoder();
const decode = new TextDecoder('utf-8', { fatal: true });
function preview(input) {
  clear();
  assert.equal(get(0), 0);
  for (const byte of encode.encode(input)) push(byte);
  const count = run();
  assert.equal(get(count), 0);
  return decode.decode(Uint8Array.from({ length: count }, (_, i) => get(i)));
}

const sample = "The gate swung open. She held her breath.\n\n“Run!” came the cry.\n\n***\n\nRain fell.";
const report = preview(sample);
assert.match(report, /Words in draft\s+14/);
assert.match(report, /4 · 4 · 3 · 2/);
assert.match(preview(''), /Paste/);
assert.match(preview('é'.repeat(8193)), /16,384/);
clear();
push(255);
assert.equal(run(), encode.encode('Input must be valid UTF-8.').length);
assert.equal(preview(sample), report);
console.log(report);
