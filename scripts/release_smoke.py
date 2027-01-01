"""Check packaged offline help and CLI/MCP processes without opening hardware."""

import argparse, itertools, json, os, queue, struct, subprocess, tempfile, threading
from pathlib import Path

HELP_FILES = ('help_index.html', 'docs/index.html', 'docs/book/index.html',
              'docs/book/getting-started.html', 'docs/book/robot-control/index.html')


def check_help(root):
    for relative in HELP_FILES:
        path = root / relative
        assert path.is_file() and path.stat().st_size > 0, path

def pe_subsystem(path):
    with path.open('rb') as f:
        f.seek(0x3C)
        pe = struct.unpack('<I', f.read(4))[0]
        f.seek(pe)
        assert f.read(4) == b'PE\0\0', path
        f.seek(pe + 24 + 68)
        return struct.unpack('<H', f.read(2))[0]


def console_exe(path):
    path = path.resolve(strict=True)
    if os.name == 'nt':
        assert pe_subsystem(path) == 3, f'{path} is not a console executable, build with the cli feature'
    return path

def check_cli(exe, cwd):
    help_text = subprocess.check_output([exe, '--help'], cwd=cwd, timeout=10).decode()
    assert 'Rust Tools Suite' in help_text and 'doctor' in help_text and 'connect' in help_text, help_text
    missing = '__RS_SMOKE_DEVICE_DOES_NOT_EXIST__'
    pair = ['--port', missing, '--baud', '115200']
    cases = [(['doctor'], 0, 'Troubleshooting system started'), (['--doctor'], 0, 'Troubleshooting system started')]
    for prefix in [[], ['connect']]:
        for fragment in [pair[:2], pair[2:]]:
            cases.append((prefix + fragment, 1, 'require both --port and --baud'))
        cases.append((prefix + pair[:-1] + ['0'], 2, '--baud'))
        cases.append((prefix + pair, 1, 'Cannot connect to ' + missing))
    cases.append((['connect'], 1, 'require both --port and --baud'))
    for argv, code, expected in cases:
        with subprocess.Popen([exe, *argv], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, cwd=cwd) as proc:
            try:
                proc.wait(timeout=12)
            except subprocess.TimeoutExpired:
                proc.kill()
                raise AssertionError(f'{argv} hung with an open input pipe')
            stdout, stderr = proc.communicate(timeout=5)
        output = (stdout + stderr).decode('utf-8', 'replace')
        assert proc.returncode == code and expected in output, (argv, proc.returncode, output[:400])
        if code == 0 and os.name == 'nt':
            assert 'System log not checked' in output and 'Event Viewer' in output
    print(f'CLI PASS: {len(cases)} redirected-input cases, both doctor forms, missing arguments, invalid baud, nonexistent device')

def check_mcp(exe, cwd, expected_version):
    env = dict(os.environ, TOKIO_WORKER_THREADS='2')
    version = subprocess.check_output([exe, '--version'], cwd=cwd, env=env, timeout=10).decode().strip()
    assert version == expected_version, version
    with subprocess.Popen([exe, '--stdio'], stdin=subprocess.PIPE, stdout=subprocess.PIPE, cwd=cwd, env=env) as proc:
        replies = queue.Queue()
        def read():
            for line in proc.stdout:
                replies.put(line)
            replies.put(b'')
        thread = threading.Thread(target=read, daemon=True)
        thread.start()
        ids = itertools.count(1)
        def request(method, params):
            msg = {'jsonrpc':'2.0', 'method':method, 'params':params}
            if not method.startswith('notifications/'):
                msg['id'] = next(ids)
            proc.stdin.write((json.dumps(msg) + '\n').encode())
            proc.stdin.flush()
            if 'id' in msg:
                line = replies.get(timeout=10)
                assert line, f'unexpected EOF for {msg}'
                reply = json.loads(line)
                assert reply['id'] == msg['id'] and reply['jsonrpc'] == '2.0', reply
                return reply
        def call(name, params=None):
            reply = request('tools/call', {'name':name, 'arguments':params or {}})
            assert 'result' in reply and not reply['result'].get('isError'), reply
            text = reply['result']['content'][0]['text']
            return text if name == 'set_pid_params' else json.loads(text)
        try:
            hello = request('initialize', {'protocolVersion':'2025-06-18', 'capabilities':{}, 'clientInfo':{'name':'smoke', 'version':'1.0'}})['result']
            assert hello['serverInfo']['version'] == version and hello['serverInfo']['name'] == 'robot-control-mcp'
            request('notifications/initialized', {})
            tools = request('tools/list', {})['result']['tools']
            assert len(tools) == 7 and {tool['name'] for tool in tools} == {'get_pid_params','set_pid_params','get_robot_state','get_state_history','get_parsed_packets','suggest_params','get_server_status'}, tools
            start = call('get_server_status')
            assert start['hardware_write_enabled'] is False and start['runtime_mode'] == 'stdio' and start['request_count'] == 1, start
            params = dict(kp=2.5, ki=0.125, kd=0.03125, setpoint=80)
            assert call('set_pid_params', params) == 'ok'
            assert call('get_pid_params') == params
            bad = request('tools/call', {'name':'set_pid_params', 'arguments':{'kp':7}})
            assert ('error' in bad or bad['result'].get('isError')), bad
            assert call('get_pid_params') == params
            assert isinstance(call('get_robot_state'), dict)
            assert call('get_state_history') == [] and call('get_parsed_packets') == []
            assert {'kp','ki','kd'} <= call('suggest_params').keys()
            final = call('get_server_status')
            assert final['request_count'] == 9 and final['hardware_write_enabled'] is False and final['version'] == version, final
            proc.stdin.close()
            assert proc.wait(timeout=10) == 0
            assert replies.get(timeout=5) == b''
            print(f'MCP {version} PASS: all 7 tools, 9 counted calls, rejected missing fields, PID readback, stdio EOF, hardware_write_enabled=false')
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait(timeout=5)

def self_test():
    with tempfile.TemporaryDirectory(prefix='release-help-test-') as directory:
        root = Path(directory)
        for relative in HELP_FILES:
            path = root / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text('help', encoding='utf-8')
        check_help(root)
        for relative in HELP_FILES:
            path = root / relative
            for content in (None, ''):
                if content is None:
                    path.unlink()
                else:
                    path.write_text(content, encoding='utf-8')
                try:
                    check_help(root)
                except AssertionError:
                    pass
                else:
                    raise AssertionError(f'accepted missing or empty help: {relative}')
            path.write_text('help', encoding='utf-8')
    print('SELF-TEST PASS: valid help plus 10 missing/empty-file rejection cases')


def main():
    if not __debug__:
        raise RuntimeError('requires assertions')
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bundle', type=Path, help='Directory containing the platform release binaries')
    parser.add_argument('--help-root', type=Path, help='Offline help directory, defaults to --bundle')
    parser.add_argument('--cli', type=Path)
    parser.add_argument('--mcp', type=Path)
    parser.add_argument('--version', default='0.3.1')
    parser.add_argument('--self-test', action='store_true')
    args = parser.parse_args()
    if args.self_test:
        self_test()
        return
    if args.bundle:
        suffix = '.exe' if os.name == 'nt' else ''
        suite = (args.bundle / ('rust_tools_suite' + suffix)).resolve(strict=True)
        if os.name == 'nt':
            assert pe_subsystem(suite) == 2, f'{suite} must preserve the GUI subsystem'
            args.cli = args.bundle / 'rust_tools_suite_cli.exe'
        else:
            args.cli = suite
        args.mcp = args.bundle / ('robot_control_mcp' + suffix)
        robot = (args.bundle / ('robot_control_rust' + suffix)).resolve(strict=True)
        version = subprocess.check_output([robot, '--version'], timeout=15).decode().strip()
        assert version == 'robot_control_rust ' + args.version, version
        check_help(args.help_root or args.bundle)
    if not (args.cli or args.mcp):
        parser.error('give --bundle DIR, --cli PATH and/or --mcp PATH')
    with tempfile.TemporaryDirectory(prefix='rust-serial-smoke-') as cwd:
        if args.mcp:
            check_mcp(console_exe(args.mcp), cwd, args.version)
        if args.cli:
            check_cli(console_exe(args.cli), cwd)
    if args.bundle:
        print('PACKAGE PASS: release entry points and offline help')


if __name__ == '__main__':
    main()
