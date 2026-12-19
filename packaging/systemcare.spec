Name: systemcare
Version: %{app_version}
Release: 1
Summary: SystemCareAssistant Linux diagnostics
License: MIT
URL: https://github.com/ar4y-dru/systemcare-assistant
BuildArch: %{_target_cpu}
Requires: tk, hicolor-icon-theme, gtk4
AutoReqProv: no

# Keep the tested Wayland-enabled package binary byte-for-byte.
%global debug_package %{nil}
%global __os_install_post %{nil}
%global _build_id_links none

%description
Check system and hardware health and manage diagnostic reports.

%install
cd %{package_source}
sh install-files.sh "%{buildroot}"

%files
%license /usr/share/licenses/systemcare/LICENSE
/usr/share/doc/systemcare/copyright
/usr/bin/systemcare
/usr/share/applications/io.github.ar4y_dru.SystemCareAssistant.desktop
/usr/share/icons/hicolor/scalable/apps/io.github.ar4y_dru.SystemCareAssistant.svg
