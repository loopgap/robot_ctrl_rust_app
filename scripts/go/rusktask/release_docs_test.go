package main

import (
	"archive/zip"
	"os"
	"path/filepath"
	"testing"
)

func TestPrebuiltReleaseDocsRequireAndCopyHelp(t *testing.T) {
	source, target := t.TempDir(), t.TempDir()
	for _, name := range []string{"help_index.html", "docs/index.html", "docs/book/index.html"} {
		if err := prepareReleaseDocs(".", target, source, false); err == nil {
			t.Fatalf("incomplete documentation accepted before %s exists", name)
		}
		if err := writeTextFile(filepath.Join(source, filepath.FromSlash(name)), "fixture for "+name, 0o644); err != nil {
			t.Fatal(err)
		}
	}
	if err := prepareReleaseDocs(".", target, source, true); err != nil {
		t.Fatal(err)
	}
	for _, name := range []string{"help_index.html", "docs/index.html", "docs/book/index.html"} {
		data, err := os.ReadFile(filepath.Join(target, filepath.FromSlash(name)))
		if err != nil || string(data) != "fixture for "+name {
			t.Fatalf("copied documentation %s mismatch: %v", name, err)
		}
	}
	archive, err := zip.OpenReader(filepath.Join(target, "docs_bundle.zip"))
	if err != nil {
		t.Fatal(err)
	}
	defer archive.Close()
	if _, err := archive.Open("book/index.html"); err != nil {
		t.Fatalf("archive cannot be expanded directly into docs: %v", err)
	}
}

func TestPrebuiltReleaseDocsCannotBeSkipped(t *testing.T) {
	for _, run := range []func([]string) int{runPackageWindowsAssets, runPackageWindowsInstaller} {
		if code := run([]string{"--skip-docs", "--docs-root", "docs"}); code != exitUsage {
			t.Errorf("conflicting documentation arguments returned %d", code)
		}
	}
}

func TestPrebuiltReleaseDocsRejectsOverlappingDirectories(t *testing.T) {
	source := t.TempDir()
	for _, name := range []string{"help_index.html", "docs/index.html", "docs/book/index.html"} {
		if err := writeTextFile(filepath.Join(source, filepath.FromSlash(name)), "preserve source", 0o644); err != nil {
			t.Fatal(err)
		}
	}
	for _, target := range []string{source, filepath.Join(source, "docs", "book")} {
		if err := prepareReleaseDocs(".", target, source, false); err == nil {
			t.Fatalf("overlapping output accepted: %s", target)
		}
	}
	if data, err := os.ReadFile(filepath.Join(source, "help_index.html")); err != nil || string(data) != "preserve source" {
		t.Fatal("rejected copy changed its source")
	}
}

func TestPrebuiltReleaseDocsRejectsLinks(t *testing.T) {
	source, target := t.TempDir(), t.TempDir()
	for _, name := range []string{"help_index.html", "docs/index.html", "docs/book/index.html"} {
		if err := writeTextFile(filepath.Join(source, filepath.FromSlash(name)), "fixture", 0o644); err != nil {
			t.Fatal(err)
		}
	}
	if err := os.Symlink(filepath.Join(source, "help_index.html"), filepath.Join(source, "docs", "linked.html")); err != nil {
		t.Skipf("symbolic links unavailable: %v", err)
	}
	if err := prepareReleaseDocs(".", target, source, false); err == nil {
		t.Fatal("documentation symlink accepted")
	}
	if fileExists(filepath.Join(target, "help_index.html")) {
		t.Fatal("copy began before rejecting the linked documentation")
	}
}
