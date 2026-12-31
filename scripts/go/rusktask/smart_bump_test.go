package main

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestUpdateManifestVersion(t *testing.T) {
	path := filepath.Join(t.TempDir(), "Cargo.toml")
	for _, dependency := range []string{
		`desktop_ui = { path = "crates/desktop_ui", version = "VERSION" }`,
		`desktop_ui = { version = "VERSION", path = "crates/desktop_ui" }`,
		`desktop_ui = { path = "crates/desktop_ui" }`,
	} {
		manifest := `[workspace.package]
version = "VERSION"

[workspace.dependencies]
` + dependency + `
gpui = { version = "0.3.0", default-features = false }
[workspace.dependencies.gpui_platform_windows]
version = "0.3.0"
`
		manifest = strings.ReplaceAll(manifest, "\n", "\r\n")
		before := strings.ReplaceAll(manifest, "VERSION", "0.3.0")
		want := strings.ReplaceAll(manifest, "VERSION", "0.3.1")
		if err := os.WriteFile(path, []byte(before), 0o644); err != nil {
			t.Fatal(err)
		}
		if err := updateManifestVersion(path, "0.3.1"); err != nil {
			t.Fatal(err)
		}
		got, err := os.ReadFile(path)
		if err != nil {
			t.Fatal(err)
		}
		if string(got) != want {
			t.Fatalf("version bump for %s produced %q, want %q", dependency, got, want)
		}
	}
}

func TestUpdateManifestVersionSkipsInheritedPackage(t *testing.T) {
	path := filepath.Join(t.TempDir(), "Cargo.toml")
	const manifest = `[package]
name = "desktop_ui"
version.workspace = true

[dependencies.gpui]
version = "0.3.0"
`
	if err := os.WriteFile(path, []byte(manifest), 0o644); err != nil {
		t.Fatal(err)
	}
	if err := updateManifestVersion(path, "0.3.1"); err != errManifestInheritsVersion {
		t.Fatalf("expected inherited version to be skipped, got %v", err)
	}
	if got, err := os.ReadFile(path); err != nil || string(got) != manifest {
		t.Fatalf("inherited manifest changed: %q (%v)", got, err)
	}
}
