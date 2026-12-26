#ifdef Isolated
#define Product "LocalOpsLiteFixture"
#else
#define Product "LocalOpsLite"
#endif

[Setup]
AppId={#Product}
AppName=Local Ops Lite
AppVersion={#LiteVersion}
AppPublisherURL=https://github.com/BigWai1312/local-ops-windows
DefaultDirName={localappdata}\Programs\{#Product}
DisableDirPage=no
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
SetupIconFile=assets\local-ops.ico
UninstallDisplayIcon={app}\local-ops-lite.exe
OutputDir={#Output}
OutputBaseFilename={#Product}-Setup
LicenseFile=..\LICENSE
Compression=lzma2/max
SolidCompression=yes
CloseApplications=no
RestartApplications=no
AppMutex=Local\LocalOpsLite.0.1
WizardStyle=modern

[Languages]
Name: "chinesesimplified"; MessagesFile: "compiler:Default.isl,assets\installer.zh-cn.isl"

[Tasks]
Name: "desktop"; Description: "创建桌面快捷方式"; Flags: unchecked
Name: "startup"; Description: "登录 Windows 后隐藏到托盘"; Flags: unchecked

[Files]
Source: "..\build\lite-payload\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

[Icons]
#ifdef Isolated
Name: "{app}\fixture"; Filename: "{app}\local-ops-lite.exe"
#else
Name: "{autoprograms}\Local Ops Lite"; Filename: "{app}\local-ops-lite.exe"
Name: "{autodesktop}\Local Ops Lite"; Filename: "{app}\local-ops-lite.exe"; Tasks: desktop
#endif

[Registry]
#ifdef Isolated
Root: HKCU; Subkey: "Software\LocalOpsLiteFixture"; ValueType: string; ValueName: "startup"; ValueData: """{app}\local-ops-lite.exe"" --background"; Tasks: startup; Flags: uninsdeletekey
#else
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "LocalOpsLite"; ValueData: """{app}\local-ops-lite.exe"" --background"; Tasks: startup; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "LocalOpsLite"; Flags: uninsdeletevalue
#endif

[Run]
Filename: "{app}\local-ops-lite.exe"; Description: "启动 Local Ops Lite"; Flags: postinstall nowait skipifsilent

[Code]
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Dir: String;
begin
  Dir := AddBackslash(ExpandConstant('{app}'));
  if FileExists(Dir + 'current.json') or DirExists(Dir + 'versions') or
     (DirExists(Dir + 'data') and not FileExists(Dir + 'local-ops-lite.exe')) then
    Result := '请选择独立的 Lite 目录，不能与旧版共享数据。'
  else Result := '';
end;
