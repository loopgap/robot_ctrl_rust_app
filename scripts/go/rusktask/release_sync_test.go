package main

import (
	"os"
	"path/filepath"
	"testing"
)

func TestReleaseSyncStrictAudit(t *testing.T) {
	root := t.TempDir()
	previous, err := os.Getwd()
	if err != nil {
		t.Fatal(err)
	}
	if err := os.Chdir(root); err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() {
		if err := os.Chdir(previous); err != nil {
			t.Error(err)
		}
	})
	t.Setenv("GIT_ALLOW_PROTOCOL", "file")
	t.Setenv("GIT_CONFIG_GLOBAL", os.DevNull)
	t.Setenv("GIT_CONFIG_NOSYSTEM", "1")
	git := func(args ...string) {
		t.Helper()
		options := []string{"-c", "user.name=Test", "-c", "user.email=test@example.invalid"}
		if _, err := runCommandCapture(root, "git", append(options, args...)); err != nil {
			t.Fatal(err)
		}
	}
	write := func(path, data string) {
		t.Helper()
		if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(path, []byte(data), 0o644); err != nil {
			t.Fatal(err)
		}
	}
	check := func(want int, args ...string) {
		t.Helper()
		if got := runReleaseSync(args); got != want {
			t.Fatalf("release-sync %v returned %d, want %d", args, got, want)
		}
	}

	write("scripts/go/rusktask/go.mod", "module test\n")
	write("Cargo.toml", "[workspace.package]\nversion = \"0.3.0\"\n")
	write("release_notes/RELEASE_NOTES_v0.3.0.md", "# v0.3.0\n")
	git("init", "-q")
	origin := filepath.Join(t.TempDir(), "origin.git")
	git("remote", "add", "origin", origin)
	check(exitExecution, "--strict")
	check(exitSuccess)
	check(exitSuccess, "--strict", "--skip-remote")

	git("commit", "--allow-empty", "-qm", "release")
	git("tag", "-a", "v0.2.3", "-m", "release")
	write("release_notes/RELEASE_NOTES_v0.2.3.md", "# v0.2.3\n")
	git("clone", "--bare", "--quiet", ".", origin)
	check(exitSuccess, "--strict")
	git("commit", "--allow-empty", "-qm", "next")
	git("tag", "-f", "v0.2.3")
	check(exitUsage, "--strict")
	check(exitSuccess)
}
