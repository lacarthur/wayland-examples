{
  inputs = {
    nixpkgs.url = "github:nixos/nixpkgs?ref=nixos-unstable";
  };
  outputs = { self, nixpkgs, ...}:
    let 
      system = "x86_64-linux";
      pkgs = import nixpkgs { inherit system; };
    in {
      devShells."${system}".default = pkgs.mkShell rec {
        packages = with pkgs; [
          rustfmt
          clippy
          rust-analyzer
          rustc
          cargo
          pkg-config
        ];

        buildInputs = with pkgs; [ 
          wayland 
          vulkan-loader # for the wgpu example
        ];

        LD_LIBRARY_PATH = "${pkgs.lib.makeLibraryPath buildInputs}";
      };
    };
}
