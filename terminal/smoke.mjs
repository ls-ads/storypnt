// Run from terminal/ after cargo build --release --target wasm32-unknown-unknown
import assert from 'node:assert/strict'
import {readFile} from 'node:fs/promises'
const wasm = await readFile(process.argv[2] ?? 'target/wasm32-unknown-unknown/release/storypnt_terminal.wasm')
const {instance} = await WebAssembly.instantiate(wasm)
const api = instance.exports
function step(payload) {
    const input = new TextEncoder().encode(JSON.stringify(payload))
    const ptr = api.reserve_input(input.length)
    assert.ok(ptr)
    new Uint8Array(api.memory.buffer, ptr, input.length).set(input)
    const n = api.render_frame()
    const output = new Uint8Array(api.memory.buffer, api.output_ptr(), n)
    const result = JSON.parse(new TextDecoder().decode(output))
    assert.equal(result.error, undefined)
    return result
}
const press = key => step({key})
const text = frame => frame.runs.map(r=>r[2]).join('')
const scenes = [{title:'Harbor',text:'One ship.'}, {title:'Coast',text:'Two boats.'}]
const draft = step({cols:80,rows:24,init:{title:'Voyage',scenes}})
const grid = Array.from({length:24},()=>Array(80).fill(" "))
for(const [x,y,run] of draft.runs) {
    for(const [i,c] of [...run].entries()) grid[y][x+i] = c
}
const panes = grid.slice(1,23).map(row=>row.join(""))

const expected = await readFile(new URL('./draft.txt',import.meta.url),'utf8')
assert.deepEqual(panes,expected.trimEnd().split(/\r?\n/))
assert.match(text(step({init:{title:'Voyage',scenes}})), /One ship/)
assert.match(text(press('j')), /Two boats/)
assert.equal(press('e').effect.text,'Two boats.')
const save = step({update:{text:'Café by the sea.'}}).effect
assert.equal(save.type, 'save')
assert.equal(save.scenes[0].text, 'One ship.')
assert.equal(save.scenes[1].text, 'Café by the sea.')
assert.equal(press('y').effect.text,'Café by the sea.')
assert.match(text(press('x')), /Words in draft\s+4/)
press('x')
assert.match(text(press('c')), /Previous edit/)
assert.equal(press('u').effect.scenes[1].text,'Two boats.')
assert.equal(press('s').effect.scenes[1].final,true)
press('g')
assert.match(text(press('t')), /Scenes/)
press('g')
assert.match(text(press('t')), /telling order/)
press('g')
assert.match(text(press('t')), /Two boats/)
for(const key of '/Harbor') press(key)
assert.match(text(press('Enter')), /One ship/)
for(const key of ['?', 'Escape','g','t','g','t','g','t','Tab','PageDown','Home','End']) {
    assert.ok(step({key,cols:40,rows:12}).runs.length)
}
assert.equal(press('q').quit,true)
assert.match(text(step({init:{text:'Single scene.'}})), /Single scene/)
console.log('Storypnt terminal WASM passed')
