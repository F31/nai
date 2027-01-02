"""Read installed MSVC/SDK identities; no installer or persistent environment edits."""
import json
import os
from pathlib import Path
import subprocess


def _program_files_x86():
    """Locate the 32-bit Program Files root without trusting the environment.

    Callers may run with a cleared environment (the avatar worker is started
    with only PATH/INCLUDE/LIB forwarded), so the installer cannot be found
    through `ProgramFiles(x86)` alone; the registry value is authoritative.
    """
    import winreg
    value = os.environ.get('ProgramFiles(x86)')
    if value:
        return value
    try:
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE,
                r'SOFTWARE\Microsoft\Windows\CurrentVersion', 0,
                winreg.KEY_READ | winreg.KEY_WOW64_64KEY) as key:
            return winreg.QueryValueEx(key, 'ProgramFilesDir (x86)')[0]
    except OSError:
        return r'C:\Program Files (x86)'


def _installer_environment():
    """Give vswhere the variables its instance store is keyed on.

    A sealed worker keeps only PATH/INCLUDE/LIB and SystemRoot, so vswhere
    cannot read `%ProgramData%\\Microsoft\\VisualStudio\\Packages\\_Instances`
    and reports no installation even when one is installed.
    """
    environment = dict(os.environ)
    system_root = environment.get('SystemRoot') or r'C:\Windows'
    drive = Path(system_root).drive or 'C:'
    for name, value in {
        'SystemRoot': system_root,
        'SystemDrive': drive,
        'ProgramData': f'{drive}\\ProgramData',
        'ProgramFiles': f'{drive}\\Program Files',
        'ProgramFiles(x86)': f'{drive}\\Program Files (x86)',
    }.items():
        environment.setdefault(name, value)
    return environment


def _local_installations():
    """Enumerate VS installations without spawning vswhere.

    The avatar worker starts with `env_clear`; vswhere's instance lookup fails
    with exit 5 inside such a sealed process even when MSVC is installed.
    Reading the installation directory directly is deterministic and needs no
    child process or environment inheritance.
    """
    import winreg
    environment = _installer_environment()
    roots = []
    try:
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE,
                r'SOFTWARE\Microsoft\VisualStudio\Setup', 0,
                winreg.KEY_READ | winreg.KEY_WOW64_64KEY) as key:
            roots.append(Path(winreg.QueryValueEx(key, 'SharedInstallationPath')[0]))
    except OSError:
        pass
    for name in ('ProgramFiles', 'ProgramFiles(x86)'):
        if environment.get(name):
            roots.append(Path(environment[name]))
    found = []
    marker = 'VC/Auxiliary/Build/Microsoft.VCToolsVersion.default.txt'
    for root in roots:
        vs = root/'Microsoft Visual Studio'
        if not vs.is_dir():
            continue
        for entry in sorted(vs.iterdir(), reverse=True):
            # Layouts vary: <root>\VS\2022\Community\VC\... and <root>\VS\18\Community\VC\...
            candidates = [entry, *sorted(entry.iterdir(), reverse=True)] if entry.is_dir() else []
            for candidate in candidates:
                if (candidate/marker).is_file():
                    found.append({'installationPath': str(candidate)})
    return found


def _vswhere_installations():
    vswhere = Path(_program_files_x86())/'Microsoft Visual Studio/Installer/vswhere.exe'
    if not vswhere.is_file():
        return []
    try:
        result = subprocess.run([str(vswhere), '-latest', '-prerelease', '-products', '*',
            '-requires', 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64', '-format', 'json', '-utf8'],
            capture_output=True, text=True, encoding='utf-8-sig', timeout=10, check=True,
            env=_installer_environment(), creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
        return json.loads(result.stdout)
    except (subprocess.CalledProcessError, OSError, ValueError, json.JSONDecodeError):
        return []


def discover_compiler():
    import winreg
    installations = _local_installations() or _vswhere_installations()
    if not installations:
        raise RuntimeError('GEMM_NATIVE_COMPILER_UNAVAILABLE')
    vc = Path(installations[0]['installationPath'])/'VC'
    version = (vc/'Auxiliary/Build/Microsoft.VCToolsVersion.default.txt').read_text().strip()
    tools = vc/'Tools/MSVC'/version
    compiler = tools/'bin/Hostx64/x64/cl.exe'
    sdk = None
    for view in (winreg.KEY_WOW64_32KEY, winreg.KEY_WOW64_64KEY):
        try:
            with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE,
                    r'SOFTWARE\Microsoft\Windows Kits\Installed Roots', 0, winreg.KEY_READ|view) as key:
                sdk = Path(winreg.QueryValueEx(key, 'KitsRoot10')[0])
                break
        except OSError:
            continue
    if sdk is None:
        raise RuntimeError('GEMM_NATIVE_COMPILER_UNAVAILABLE')
    versions = [p.name for p in (sdk/'Include').iterdir()
        if p.is_dir() and all(x.isdecimal() for x in p.name.split('.'))]
    for sdk_version in sorted(versions, key=lambda v:tuple(map(int,v.split('.'))), reverse=True):
        includes = [tools/'include', *[sdk/'Include'/sdk_version/name for name in ('ucrt','shared','um')]]
        libraries = [tools/'lib/x64', sdk/'Lib'/sdk_version/'ucrt/x64', sdk/'Lib'/sdk_version/'um/x64']
        if compiler.is_file() and all(p.is_dir() for p in [*includes,*libraries]):
            return dict(compiler=str(compiler), includes=list(map(str,includes)),libraries=list(map(str,libraries)),
                environment=dict(VCINSTALLDIR=str(vc), VCToolsVersion=version, WindowsSdkDir=str(sdk),
                    WindowsSDKVersion=sdk_version))
    raise RuntimeError('GEMM_NATIVE_COMPILER_UNAVAILABLE')
