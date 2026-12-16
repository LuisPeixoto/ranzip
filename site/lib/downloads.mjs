// The files of a release, by name. The names follow what .github/workflows/release.yml uploads (Tauri's installers, the command
// line archives and the checksums), so the pages link straight to them for the version in Cargo.toml.

/** { groups: [{ id, items: [{ name, label, url }] }], checksums, releases } for `version`. */
export function downloads(site, version) {
  const base = `${site.repo}/releases/download/v${version}`;
  const file = (label, name) => ({ label, name, url: `${base}/${name}` });
  const targets = (list) => list.map(([label, target, ext]) => file(label, `ranzip-${version}-${target}.${ext}`));
  return {
    app: [
      { id: "mac", items: [file("Apple silicon", `Ranzip_${version}_aarch64.dmg`), file("Intel", `Ranzip_${version}_x64.dmg`)] },
      { id: "win", items: [file(".msi", `Ranzip_${version}_x64_en-US.msi`), file(".exe", `Ranzip_${version}_x64-setup.exe`)] },
      { id: "linux", items: [file(".AppImage", `Ranzip_${version}_amd64.AppImage`), file(".deb", `Ranzip_${version}_amd64.deb`), file(".rpm", `Ranzip-${version}-1.x86_64.rpm`)] },
    ],
    cli: targets([
      ["macOS, Apple silicon", "aarch64-apple-darwin", "tar.gz"],
      ["macOS, Intel", "x86_64-apple-darwin", "tar.gz"],
      ["Windows", "x86_64-pc-windows-msvc", "zip"],
      ["Linux, x86_64", "x86_64-unknown-linux-musl", "tar.gz"],
      ["Linux, arm64", "aarch64-unknown-linux-gnu", "tar.gz"],
    ]),
    checksums: file("SHA256SUMS", "SHA256SUMS"),
    tag: `${site.repo}/releases/tag/v${version}`,
  };
}
