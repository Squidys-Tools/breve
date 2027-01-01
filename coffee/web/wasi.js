// The few things Rust's standard library asks of a system, answered by the page. The build targets
// WASI because breve's rules use `std::time::Instant`, which has no clock on the plain web target.
// Coffee's own loader passes only its own imports, so these are added as the module is instantiated.
const instantiate = WebAssembly.instantiate.bind(WebAssembly);

WebAssembly.instantiateStreaming = async (response, imports) =>
    WebAssembly.instantiate(await (await response).arrayBuffer(), imports);

WebAssembly.instantiate = async (source, imports) => {
    if (!imports?.coffee) return instantiate(source, imports);
    let memory;
    const view = () => new DataView(memory.buffer);
    const bytes = (at, length) => new Uint8Array(memory.buffer, at, length);
    const wasi_snapshot_preview1 = {
        clock_time_get(clock, _precision, out) {
            const ms = clock === 0 ? Date.now() : performance.now();
            view().setBigUint64(out, BigInt(Math.round(ms * 1e6)), true);
            return 0;
        },
        random_get(at, length) {
            crypto.getRandomValues(bytes(at, length));
            return 0;
        },
        environ_get: () => 0,
        environ_sizes_get(count, size) {
            view().setUint32(count, 0, true);
            view().setUint32(size, 0, true);
            return 0;
        },
        fd_write(_fd, list, count, written) {
            let text = '', total = 0;
            for (let i = 0; i < count; i++) {
                const at = view().getUint32(list + i * 8, true);
                const length = view().getUint32(list + i * 8 + 4, true);
                text += new TextDecoder().decode(bytes(at, length).slice());
                total += length;
            }
            console.error(text);
            view().setUint32(written, total, true);
            return 0;
        },
        proc_exit(code) {
            throw new Error(`breve stopped with code ${code}`);
        },
    };
    const made = await instantiate(source, { ...imports, wasi_snapshot_preview1 });
    memory = made.instance.exports.memory;
    made.instance.exports._initialize?.();
    return made;
};
