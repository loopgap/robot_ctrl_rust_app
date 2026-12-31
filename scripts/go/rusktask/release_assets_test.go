package main

import (
	"crypto/sha256"
	"fmt"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
)

func TestDefaultReleaseAssetsAndChecksums(t *testing.T) {
	const prefix = "robot_control_suite_0.3.0_"
	for _, dir := range []string{"release_artifacts", "release_files"} {
		t.Run(dir, func(t *testing.T) {
			root := t.TempDir()
			output := filepath.Join(root, dir)
			names := []string{prefix + "windows_x64-setup.exe", prefix + "amd64.deb", prefix + "windows_x64_portable.zip", prefix + "macos_universal.tar.gz"}
			var wantAssets []string
			for _, name := range names {
				path := filepath.Join(output, name)
				if err := writeTextFile(path, name, 0o644); err != nil {
					t.Fatal(err)
				}
				wantAssets = append(wantAssets, path)
			}
			if err := writeTextFile(filepath.Join(output, "trace.log.gz"), "log", 0o644); err != nil {
				t.Fatal(err)
			}
			manifest, err := writeReleaseChecksums(output)
			if err != nil {
				t.Fatal(err)
			}
			wantAssets = append(wantAssets, manifest)
			if got := defaultReleaseAssets(root, "0.3.0"); !slices.Equal(got, wantAssets) {
				t.Fatalf("got assets %v, want %v", got, wantAssets)
			}
			data, err := os.ReadFile(manifest)
			if err != nil {
				t.Fatal(err)
			}
			slices.Sort(names)
			var wantChecksums strings.Builder
			for _, name := range names {
				fmt.Fprintf(&wantChecksums, "%x  %s\n", sha256.Sum256([]byte(name)), name)
			}
			if string(data) != wantChecksums.String() {
				t.Fatalf("unexpected checksums: %s", data)
			}
		})
	}
}

func TestDefaultReleaseAssetsLegacyLayout(t *testing.T) {
	root := t.TempDir()
	want := []string{
		filepath.Join(root, "release_artifacts", "windows-x64", "installer", "robot_control_suite_0.2.3_windows_x64-setup.exe"),
		filepath.Join(root, "dist", "robot_control_suite_0.2.3_amd64.deb"),
		filepath.Join(root, "artifacts", "checksums-sha256.txt"),
	}
	for _, path := range want {
		if err := writeTextFile(path, "test", 0o644); err != nil {
			t.Fatal(err)
		}
	}
	if got := defaultReleaseAssets(root, "0.2.3"); !slices.Equal(got, want) {
		t.Fatalf("got assets %v, want %v", got, want)
	}
}
