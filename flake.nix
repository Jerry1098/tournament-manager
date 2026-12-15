{
  description = "tournament-manager dev environment";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { nixpkgs, ... }:
    let
      forAllSystems = nixpkgs.lib.genAttrs [ "x86_64-linux" "aarch64-linux" ];
    in {
      devShells = forAllSystems (system:
        let pkgs = nixpkgs.legacyPackages.${system};
        in {
          default = pkgs.mkShell {
            packages = with pkgs; [
              bun
              nodejs # shebang of vite / svelte-check / tauri CLIs
              cargo
              rustc
              clippy
              rustfmt
              pkg-config
              webkitgtk_4_1
              gtk3
              librsvg
              libayatana-appindicator
              openssl
            ];

            # The prebuilt Tauri CLI from npm links against liblzma
            LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath [ pkgs.xz ];

            # GTK file dialogs abort without their GSettings schemas
            shellHook = ''
              export XDG_DATA_DIRS="$GSETTINGS_SCHEMAS_PATH''${XDG_DATA_DIRS:+:$XDG_DATA_DIRS}"
            '';
          };
        });
    };
}
