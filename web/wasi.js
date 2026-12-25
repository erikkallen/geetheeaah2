// The few system calls wasi-libc (under Luau) imports. No files, no environment.
let memory;
export const setMemory = (m) => { memory = m; };
const view = () => new DataView(memory.buffer);
const BADF = 8;

export function clock_time_get(id, _precision, out) {
  const ms = id === 0 ? Date.now() : performance.now();
  view().setBigUint64(out, BigInt(Math.round(ms * 1e6)), true);
  return 0;
}
export function clock_res_get(_id, out) { view().setBigUint64(out, 1000000n, true); return 0; }
export function fd_write(fd, iovs, n, written) {
  let text = "", total = 0;
  for (let i = 0; i < n; i++) {
    const ptr = view().getUint32(iovs + i * 8, true), len = view().getUint32(iovs + i * 8 + 4, true);
    text += new TextDecoder().decode(new Uint8Array(memory.buffer, ptr, len));
    total += len;
  }
  (fd === 2 ? console.error : console.log)(text);
  view().setUint32(written, total, true);
  return 0;
}
export function environ_sizes_get(count, size) { view().setUint32(count, 0, true); view().setUint32(size, 0, true); return 0; }
export const environ_get = () => 0;
export const fd_close = () => BADF;
export const fd_read = () => BADF;
export const fd_seek = () => BADF;
export const fd_fdstat_get = () => BADF;
export const fd_fdstat_set_flags = () => BADF;
export const fd_prestat_get = () => BADF;
export const fd_prestat_dir_name = () => BADF;
export const path_open = () => BADF;
export function random_get(ptr, len) { crypto.getRandomValues(new Uint8Array(memory.buffer, ptr, len)); return 0; }
export function proc_exit(code) { throw new Error(`exit ${code}`); }
