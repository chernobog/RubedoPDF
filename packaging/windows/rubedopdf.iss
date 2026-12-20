#ifndef MyAppVersion
  #define MyAppVersion "0.2.2"
#endif

[Setup]
AppId={{8F6E2C4A-4B5D-4D3E-9B81-2A7F6C4E1D90}
AppName=RubedoPDF
AppVersion={#MyAppVersion}
AppPublisher=Chernobog
DefaultDirName={autopf}\rubedopdf
DefaultGroupName=RubedoPDF
PrivilegesRequiredOverridesAllowed=dialog commandline
OutputDir=..\..\dist
OutputBaseFilename=rubedopdf-{#MyAppVersion}-windows-x86_64-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ChangesAssociations=yes
SetupIconFile=..\assets\rubedopdf.ico
UninstallDisplayIcon={app}\rubedopdf.ico

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\..\target\release\rubedopdf.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\pdfium.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\THIRD_PARTY_LICENSES.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\rubedopdf.ico"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\rubedopdf"; Filename: "{app}\rubedopdf.exe"; IconFilename: "{app}\rubedopdf.ico"
Name: "{group}\Uninstall rubedopdf"; Filename: "{uninstallexe}"
Name: "{autodesktop}\rubedopdf"; Filename: "{app}\rubedopdf.exe"; IconFilename: "{app}\rubedopdf.ico"; Tasks: desktopicon

[Registry]
; Register rubedopdf in Windows "Open with" for .pdf without hijacking the user's default viewer
Root: HKA; Subkey: "Software\Classes\.pdf\OpenWithProgids"; ValueType: string; ValueName: "rubedopdf.pdf"; ValueData: ""; Flags: uninsdeletevalue
Root: HKA; Subkey: "Software\Classes\rubedopdf.pdf"; ValueType: string; ValueName: ""; ValueData: "PDF Document"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\rubedopdf.pdf\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\rubedopdf.exe"" ""%1"""

[Run]
Filename: "{app}\rubedopdf.exe"; Description: "{cm:LaunchProgram,rubedopdf}"; Flags: nowait postinstall skipifsilent
