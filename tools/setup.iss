#define Name "VibeView"
#define Page "https://github.com/Henny263462/vibeview"
#define Base Pos("-", Version) > 0 ? Copy(Version, 1, Pos("-", Version) - 1) : Version

[Setup]
AppId={{C384B36E-34F8-4F91-B4A3-8E4AA3C60A33}
AppName={#Name}
AppVersion={#Version}
AppVerName={#Name}
AppPublisher={#Name}
AppPublisherURL={#Page}
AppSupportURL={#Page}/issues
VersionInfoVersion={#Base}
DefaultDirName={autopf}\{#Name}
DisableProgramGroupPage=yes
DisableWelcomePage=yes
DisableDirPage=yes
DisableReadyPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
WizardStyle=modern dynamic
SetupIconFile=..\crates\app\assets\vibeview.ico
UninstallDisplayIcon={app}\VibeView.exe
UninstallDisplayName={#Name}
Compression=lzma2
SolidCompression=yes
CloseApplications=yes
RestartApplications=no
ChangesAssociations=yes
OutputDir={#Ship}
OutputBaseFilename=VibeView-Setup

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "de"; MessagesFile: "compiler:Languages\German.isl"

[CustomMessages]
en.ChooseDefault=Choose VibeView as the app for PDFs in the Windows settings
de.ChooseDefault=VibeView in den Windows-Einstellungen als App für PDFs auswählen

[Tasks]
Name: "desk"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "{#Ship}\VibeView.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Ship}\Licenses.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#Name}"; Filename: "{app}\VibeView.exe"
Name: "{autodesktop}\{#Name}"; Filename: "{app}\VibeView.exe"; Tasks: desk

[Registry]
Root: HKCU; Subkey: "Software\Classes\VibeView.pdf"; ValueType: string; ValueData: "PDF"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\VibeView.pdf\DefaultIcon"; ValueType: string; ValueData: "{app}\VibeView.exe,-2"
Root: HKCU; Subkey: "Software\Classes\VibeView.pdf\Application"; ValueType: string; ValueName: "ApplicationName"; ValueData: "{#Name}"
Root: HKCU; Subkey: "Software\Classes\VibeView.pdf\Application"; ValueType: string; ValueName: "ApplicationIcon"; ValueData: "{app}\VibeView.exe,-1"
Root: HKCU; Subkey: "Software\Classes\VibeView.pdf\shell\open\command"; ValueType: string; ValueData: """{app}\VibeView.exe"" ""%1"""
Root: HKCU; Subkey: "Software\Classes\.pdf\OpenWithProgids"; ValueType: string; ValueName: "VibeView.pdf"; ValueData: ""; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\VibeView"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\VibeView\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "{#Name}"
Root: HKCU; Subkey: "Software\VibeView\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "{#Name}"
Root: HKCU; Subkey: "Software\VibeView\Capabilities"; ValueType: string; ValueName: "ApplicationIcon"; ValueData: "{app}\VibeView.exe,-1"
Root: HKCU; Subkey: "Software\VibeView\Capabilities\FileAssociations"; ValueType: string; ValueName: ".pdf"; ValueData: "VibeView.pdf"
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "VibeView"; ValueData: "Software\VibeView\Capabilities"; Flags: uninsdeletevalue

[Run]
Filename: "{app}\VibeView.exe"; Description: "{cm:LaunchProgram,{#Name}}"; Flags: nowait postinstall skipifsilent
Filename: "ms-settings:defaultapps?registeredAppUser=VibeView"; Description: "{cm:ChooseDefault}"; Flags: shellexec nowait postinstall skipifsilent unchecked

[UninstallDelete]
Type: files; Name: "{app}\VibeView.exe.old-*"
Type: files; Name: "{app}\VibeView.exe.new-*"
