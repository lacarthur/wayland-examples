{
  inputs = {
    nixpkgs.url = "github:nixos/nixpkgs?ref=nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
  };
  outputs = { self, nixpkgs, flake-utils, ...}:
    flake-utils.lib.eachDefaultSystem(system:
      let 
        pkgs = import nixpkgs { inherit system; };
      in with pkgs; rec {
          devShell = mkShell rec {
            packages = [
              rustfmt
              clippy
              rust-analyzer
              cargo
              rustc
              wayland
              vulkan-loader
            ];

            buildInputs = [ pkgs.pkg-config ];

            # env.RUST_SRC_PATH = "${pkgs.rust.packages.stable.rustPlatform.rustLibSrc}";
            LD_LIBRARY_PATH = "${lib.makeLibraryPath [ vulkan-loader ]}";
          };
    });
}
