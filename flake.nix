{
  description = "Beamline - DMX Lighting Console & 3D Visualizer (Tauri + Rust)";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  };

  outputs =
    { self, nixpkgs }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAllSystems =
        f:
        nixpkgs.lib.genAttrs systems (
          system:
          f (
            import nixpkgs {
              inherit system;
            }
          )
        );
    in
    {
      devShells = forAllSystems (
        pkgs:
        let
          libraries = with pkgs; [
            alsa-lib
            at-spi2-atk
            atkmm
            cairo
            gdk-pixbuf
            glib
            glib-networking
            gsettings-desktop-schemas
            gtk3
            harfbuzz
            libayatana-appindicator
            librsvg
            libsoup_3
            openssl
            pango
            stdenv.cc.cc.lib
            udev
            webkitgtk_4_1
            xz
          ];

          packages = with pkgs; [
            # Rust toolchain
            rustc
            cargo
            clippy
            rustfmt
            rust-analyzer

            # Tauri & build tools
            cargo-tauri
            pkg-config
            gobject-introspection

            # Frontend runtime
            nodejs
            bun
          ];
        in
        {
          default = pkgs.mkShell {
            nativeBuildInputs = packages;
            buildInputs = libraries;

            RUST_SRC_PATH = "${pkgs.rustPlatform.rustLibSrc}";
            GIO_MODULE_DIR = "${pkgs.glib-networking}/lib/gio/modules";
            OPENSSL_NO_VENDOR = 1;

            shellHook = ''
              export LD_LIBRARY_PATH="${pkgs.lib.makeLibraryPath libraries}''${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
              export XDG_DATA_DIRS="${pkgs.gsettings-desktop-schemas}/share/gsettings-schemas/${pkgs.gsettings-desktop-schemas.name}:${pkgs.gtk3}/share/gsettings-schemas/${pkgs.gtk3.name}''${XDG_DATA_DIRS:+:$XDG_DATA_DIRS}"

              # Note: On NVIDIA + Wayland, if WebKitGTK renders a blank window, try:
              # export WEBKIT_DISABLE_DMABUF_RENDERER=1
            '';
          };
        }
      );
    };
}
