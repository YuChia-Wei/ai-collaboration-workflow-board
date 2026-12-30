// Run a local Debian x64 build or test with only the listed files visible.
import { existsSync, readdirSync, realpathSync } from "node:fs";

const base = ["--die-with-parent", "--unshare-pid", "--dev", "/dev", "--proc", "/proc",
  "--setenv", "HOME", "/tmp", "--setenv", "LANG", "C.UTF-8"];
export const common = ["--tmpfs", "/tmp", "--clearenv", ...base];
const lib = "/usr/lib/x86_64-linux-gnu";

export function mount(file, path = file) {
  return ["--ro-bind", realpathSync(file), path];
}

export function systemLibraries() {
  if (readdirSync(lib, { recursive: true }).some(file => /(^|\/)(dotnet|lib(coreclr|hostfxr|hostpolicy|node)\.so)(\.|$)/i.test(file))) {
    throw new Error("Use a clean Debian system library directory without Node or .NET runtimes.");
  }
  return [...mount(lib), ...mount("/usr/lib64"), "--symlink", "usr/lib", "/lib", "--symlink", "usr/lib64", "/lib64"];
}

// Resolve only the private Xvfb socket and its cookie inside the xvfb-run child.
// The application sees an isolated network namespace and no shell or backend.
export function offlineX11(executable, extra = []) {
  const resources = ["/etc/fonts", "/usr/share/fonts", "/usr/share/X11", "/usr/share/glvnd", "/etc/ld.so.cache"];
  return ["sh", "-ec",
    'socket="/tmp/.X11-unix/X${DISPLAY#:}"; exec bwrap --tmpfs /tmp --clearenv --setenv DISPLAY "$DISPLAY" ' +
    '--ro-bind "$socket" "$socket" --ro-bind "$XAUTHORITY" /tmp/Xauthority --setenv XAUTHORITY /tmp/Xauthority "$@"',
    "xvfb-child", ...base, "--unshare-net", ...systemLibraries(), ...resources.filter(existsSync).flatMap(path => mount(path)),
    "--setenv", "LIBGL_ALWAYS_SOFTWARE", "1", "--setenv", "PATH", "/empty", ...mount(executable, "/app/desktop"),
    "--chdir", "/tmp", ...extra, "/app/desktop"];
}
