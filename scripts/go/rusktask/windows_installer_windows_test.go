//go:build windows

package main

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestWindowsInstallerNSISVersion(t *testing.T) {
	template, err := os.ReadFile(filepath.Join("..", "..", "nsis", "installer.nsi"))
	if err != nil {
		t.Fatal(err)
	}
	crlf := strings.ReplaceAll(strings.ReplaceAll(string(template), "\r\n", "\n"), "\n", "\r\n")
	for _, version := range []string{"0.3.0", "0.3.0-rc.1"} {
		rendered := renderWindowsInstallerNSIS(crlf, version, "stage", "output")
		if !strings.Contains(rendered, `VIProductVersion "0.3.0.0"`) ||
			!strings.Contains(rendered, `VIAddVersionKey "ProductVersion" "`+version+`"`) ||
			strings.Count(rendered, `OutFile "`) != 1 {
			t.Fatalf("invalid NSIS rendering for %s:\n%s", version, rendered)
		}
	}
}

func TestIExpressDocsMatchInstallerPayload(t *testing.T) {
	for _, includeDocs := range []bool{false, true} {
		stage := t.TempDir()
		sedPath := filepath.Join(stage, "setup.sed")
		if err := writeIExpressFiles(stage, sedPath, "setup.exe", "0.3.0", includeDocs); err != nil {
			t.Fatal(err)
		}
		for _, path := range []string{sedPath, filepath.Join(stage, "install.ps1")} {
			data, err := os.ReadFile(path)
			if err != nil {
				t.Fatal(err)
			}
			for _, name := range []string{"help_index.html", "docs_bundle.zip"} {
				if strings.Contains(string(data), name) != includeDocs {
					t.Errorf("%s refers to %s inconsistently with includeDocs=%t", path, name, includeDocs)
				}
			}
		}
	}
}

func TestRenderWindowsInstallerNSISUsesNativePaths(t *testing.T) {
	template := strings.Join([]string{
		`Name "Robot Control Suite ${VERSION}"`,
		`OutFile "robot_control_suite_${VERSION}_windows_x64-setup.exe"`,
		`Section "Install"`,
		`    SetOutPath "$INSTDIR"`,
		`    File "target\release\robot_control_rust.exe"`,
		`    File "target\release\rust_tools_suite.exe"`,
		`SectionEnd`,
	}, "\n")
	repoRoot := `D:\a\robot_ctrl_rust_app\robot_ctrl_rust_app`
	stageDir := filepath.Join(repoRoot, `release_artifacts\windows-x64\stage`)
	outputDir := filepath.Join(repoRoot, `release_artifacts\windows-x64\installer`)

	rendered := renderWindowsInstallerNSIS(template, "0.1.9", stageDir, outputDir)

	if strings.Contains(rendered, "D:/a/") {
		t.Fatalf("rendered NSIS script contains POSIX-style GitHub Actions path:\n%s", rendered)
	}

	expectedMainFile := fmt.Sprintf(`File %q`, filepath.Clean(filepath.Join(stageDir, "robot_control_rust.exe")))
	if !strings.Contains(rendered, expectedMainFile) {
		t.Fatalf("rendered NSIS script missing main executable File line %q:\n%s", expectedMainFile, rendered)
	}

	expectedSuiteFile := fmt.Sprintf(`File %q`, filepath.Clean(filepath.Join(stageDir, "rust_tools_suite.exe")))
	if !strings.Contains(rendered, expectedSuiteFile) {
		t.Fatalf("rendered NSIS script missing suite executable File line %q:\n%s", expectedSuiteFile, rendered)
	}

	expectedOutFile := fmt.Sprintf(
		`OutFile %q`,
		filepath.Clean(filepath.Join(outputDir, "robot_control_suite_0.1.9_windows_x64-setup.exe")),
	)
	if !strings.Contains(rendered, expectedOutFile) {
		t.Fatalf("rendered NSIS script missing installer OutFile line %q:\n%s", expectedOutFile, rendered)
	}

	for _, stale := range []string{
		`File "target\release\robot_control_rust.exe"`,
		`File "target\release\rust_tools_suite.exe"`,
		`OutFile "robot_control_suite_${VERSION}_windows_x64-setup.exe"`,
	} {
		if strings.Contains(rendered, stale) {
			t.Fatalf("rendered NSIS script still contains stale template token %q:\n%s", stale, rendered)
		}
	}
}
