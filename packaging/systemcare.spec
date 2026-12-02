Name: systemcare
Version: %{app_version}
Release: 1
Summary: SystemCareAssistant Linux diagnostics
License: Unspecified
URL: https://github.com/ar4y-dru/systemcare-assistant
BuildArch: x86_64
Requires: tk, hicolor-icon-theme
AutoReqProv: no

# Keep the tested static release binary byte-for-byte.
%global debug_package %{nil}
%global __os_install_post %{nil}
%global _build_id_links none

%description
Check system and hardware health and manage diagnostic reports.

%install
cd %{package_source}
sh install-files.sh "%{buildroot}"

%files
/usr/bin/systemcare
/usr/share/applications/io.github.ar4y_dru.SystemCareAssistant.desktop
/usr/share/icons/hicolor/scalable/apps/io.github.ar4y_dru.SystemCareAssistant.svg
