export const PLATFORM_TARGETS = Object.freeze([
  {
    rustTriple: 'aarch64-apple-darwin',
    napiAbi: 'darwin-arm64',
    npmDir: 'darwin-arm64',
    pkgName: '@ngrs/darwin-arm64',
    nodeFile: 'ngrs.darwin-arm64.node',
    os: 'darwin',
    arch: 'arm64',
  },
  {
    rustTriple: 'x86_64-apple-darwin',
    napiAbi: 'darwin-x64',
    npmDir: 'darwin-x64',
    pkgName: '@ngrs/darwin-x64',
    nodeFile: 'ngrs.darwin-x64.node',
    os: 'darwin',
    arch: 'x64',
  },
  {
    rustTriple: 'x86_64-unknown-linux-gnu',
    napiAbi: 'linux-x64-gnu',
    npmDir: 'linux-x64-gnu',
    pkgName: '@ngrs/linux-x64-gnu',
    nodeFile: 'ngrs.linux-x64-gnu.node',
    os: 'linux',
    arch: 'x64',
    libc: 'glibc',
  },
  {
    rustTriple: 'x86_64-unknown-linux-musl',
    napiAbi: 'linux-x64-musl',
    npmDir: 'linux-x64-musl',
    pkgName: '@ngrs/linux-x64-musl',
    nodeFile: 'ngrs.linux-x64-musl.node',
    os: 'linux',
    arch: 'x64',
    libc: 'musl',
  },
  {
    rustTriple: 'aarch64-unknown-linux-gnu',
    napiAbi: 'linux-arm64-gnu',
    npmDir: 'linux-arm64-gnu',
    pkgName: '@ngrs/linux-arm64-gnu',
    nodeFile: 'ngrs.linux-arm64-gnu.node',
    os: 'linux',
    arch: 'arm64',
    libc: 'glibc',
  },
  {
    rustTriple: 'aarch64-unknown-linux-musl',
    napiAbi: 'linux-arm64-musl',
    npmDir: 'linux-arm64-musl',
    pkgName: '@ngrs/linux-arm64-musl',
    nodeFile: 'ngrs.linux-arm64-musl.node',
    os: 'linux',
    arch: 'arm64',
    libc: 'musl',
  },
  {
    rustTriple: 'x86_64-pc-windows-msvc',
    napiAbi: 'win32-x64-msvc',
    npmDir: 'win32-x64',
    pkgName: '@ngrs/win32-x64',
    nodeFile: 'ngrs.win32-x64-msvc.node',
    os: 'win32',
    arch: 'x64',
  },
  {
    rustTriple: 'aarch64-pc-windows-msvc',
    napiAbi: 'win32-arm64-msvc',
    npmDir: 'win32-arm64',
    pkgName: '@ngrs/win32-arm64',
    nodeFile: 'ngrs.win32-arm64-msvc.node',
    os: 'win32',
    arch: 'arm64',
  },
]);

export function detectHostPlatformTarget() {
  const { platform, arch } = process;
  if (platform === 'linux') {
    let isMusl = false;
    try {
      const rep = process.report?.getReport?.();
      const header = typeof rep === 'string' ? JSON.parse(rep).header : rep?.header;
      isMusl = !header?.glibcVersionRuntime;
    } catch {
      isMusl = false;
    }
    const libc = isMusl ? 'musl' : 'glibc';
    return PLATFORM_TARGETS.find(
      (t) => t.os === 'linux' && t.arch === arch && t.libc === libc,
    );
  }
  return PLATFORM_TARGETS.find((t) => t.os === platform && t.arch === arch);
}
