//go:build windows

package main

import (
	"fmt"
	"os"
	"os/exec"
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
		`    File "target\release\robot_control_mcp.exe"`,
		`    File "target\release\rust_tools_suite_cli.exe"`,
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
	if !strings.Contains(rendered, fmt.Sprintf(`File %q`, filepath.Join(stageDir, "robot_control_mcp.exe"))) {
		t.Fatalf("rendered NSIS script missing MCP executable:\n%s", rendered)
	}
	if !strings.Contains(rendered, fmt.Sprintf(`File %q`, filepath.Join(stageDir, "rust_tools_suite_cli.exe"))) {
		t.Fatalf("rendered NSIS script missing CLI executable:\n%s", rendered)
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
		`File "target\release\robot_control_mcp.exe"`,
		`File "target\release\rust_tools_suite_cli.exe"`,
		`OutFile "robot_control_suite_${VERSION}_windows_x64-setup.exe"`,
	} {
		if strings.Contains(rendered, stale) {
			t.Fatalf("rendered NSIS script still contains stale template token %q:\n%s", stale, rendered)
		}
	}
}

func TestWindowsInstallerDocumentationPreservesUnownedFiles(t *testing.T) {
	stage := t.TempDir()
	for _, relative := range []string{"ARCHITECTURE_AND_USAGE.md", "help_index.html", "docs/index.html", "docs/book/nested/file$1.html"} {
		if err := writeTextFile(filepath.Join(stage, filepath.FromSlash(relative)), "fixture", 0o644); err != nil {
			t.Fatal(err)
		}
	}
	template := "    ; @INSTALL_DOCUMENTATION@\n    ; @UNINSTALL_DOCUMENTATION@"
	rendered, err := renderWindowsInstallerDocumentation(template, stage)
	if err != nil {
		t.Fatal(err)
	}
	for _, relative := range []string{"ARCHITECTURE_AND_USAGE.md", "help_index.html", `docs\index.html`, `docs\book\nested\file$$1.html`} {
		if !strings.Contains(rendered, `Delete "$INSTDIR\`+relative+`"`) {
			t.Errorf("uninstall missing exact file %s:\n%s", relative, rendered)
		}
	}
	if strings.Contains(rendered, "/r") || strings.Contains(rendered, "*") || strings.Contains(rendered, "@INSTALL_") || strings.Contains(rendered, "@UNINSTALL_") {
		t.Fatalf("unsafe or incomplete documentation uninstall:\n%s", rendered)
	}
	child := strings.Index(rendered, `RMDir "$INSTDIR\docs\book\nested"`)
	parent := strings.Index(rendered, `RMDir "$INSTDIR\docs"`)
	if child < 0 || parent <= child {
		t.Fatalf("documentation directories must be removed child first:\n%s", rendered)
	}
}

func TestIExpressNoLaunchInstallsPayload(t *testing.T) {
	for _, includeDocs := range []bool{false, true} {
		t.Run(fmt.Sprint(includeDocs), func(t *testing.T) {
			stage, target := t.TempDir(), t.TempDir()
			files := []string{"robot_control_rust.exe", "rust_tools_suite.exe", "robot_control_mcp.exe", "rust_tools_suite_cli.exe", "ARCHITECTURE_AND_USAGE.md"}
			for _, name := range files {
				if err := writeTextFile(filepath.Join(stage, name), "fixture for "+name, 0o644); err != nil {
					t.Fatal(err)
				}
			}
			if includeDocs {
				for _, name := range []string{"help_index.html", "docs/index.html", "docs/book/index.html"} {
					if err := writeTextFile(filepath.Join(stage, filepath.FromSlash(name)), "fixture for "+name, 0o644); err != nil {
						t.Fatal(err)
					}
				}
				if err := zipDirContents(filepath.Join(stage, "docs"), filepath.Join(stage, "docs_bundle.zip")); err != nil {
					t.Fatal(err)
				}
				files = append(files, "help_index.html", "docs/index.html", "docs/book/index.html")
			}
			if err := writeIExpressFiles(stage, filepath.Join(stage, "setup.sed"), "setup.exe", "0.3.1", includeDocs); err != nil {
				t.Fatal(err)
			}
			if err := writeTextFile(filepath.Join(target, "user-sentinel.txt"), "keep", 0o644); err != nil {
				t.Fatal(err)
			}
			command := exec.Command("powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", filepath.Join(stage, "install.ps1"), "-InstallDir", target, "-NoLaunch")
			if output, err := command.CombinedOutput(); err != nil {
				probe, _ := exec.Command("powershell.exe", "-NoProfile", "-Command", `$PSVersionTable.PSVersion.ToString(); Get-Module -ListAvailable Microsoft.PowerShell.Archive | Select-Object Version,Path | Format-List; (Get-Command Expand-Archive).Definition | Select-String 'ExtractToDirectory'`).CombinedOutput()
				t.Fatalf("headless install failed: %v\n%s\n%s", err, output, probe)
			}
			for _, name := range files {
				want, err := os.ReadFile(filepath.Join(stage, filepath.FromSlash(name)))
				if err != nil {
					t.Fatal(err)
				}
				got, err := os.ReadFile(filepath.Join(target, filepath.FromSlash(name)))
				if err != nil || string(got) != string(want) {
					t.Errorf("installed %s does not match payload: %v", name, err)
				}
			}
			if data, err := os.ReadFile(filepath.Join(target, "user-sentinel.txt")); err != nil || string(data) != "keep" {
				t.Fatal("installation changed an unrelated file")
			}
		})
	}
}
