{
  description = "An mdBook preprocessor for checked Clash examples";

  inputs = {
    # Keep this as an independent input so consumers can select another Clash
    # release with `--override-input clash-compiler ...`.
    clash-compiler.url = "github:clash-lang/clash-compiler/v1.10.1";
    clash-compiler.inputs.nixpkgs.follows = "nixpkgs";
    clash-compiler.inputs.flake-utils.inputs.systems.follows = "systems";

    # Older Clash releases use flake-utils' default list, which includes
    # x86_64-darwin, a platform no longer supported by nixpkgs-unstable.
    systems = {
      url = "path:./nix/systems";
      flake = false;
    };

    # Custom surfer package with the command-mode
    # We do not make this follow clash' nixpkgs, as it requires a newer version of rustc
    surfer.url = "gitlab:jaschutte1/surfer/command-mode";

    # Pin one doctest implementation across all supported Clash/GHC pairs. The
    # driver uses its internal parser and runner APIs so Markdown transcripts
    # have the same behavior on every CI lane.
    doctest-src = {
      url = "https://hackage.haskell.org/package/doctest-0.24.3/doctest-0.24.3.tar.gz";
      flake = false;
    };

    # Share one package set between the build tools and the selected Clash release.
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";

    clash-shockwaves = {
      url = "github:clash-lang/clash-shockwaves";
      inputs.clash-compiler.follows = "clash-compiler";
    };
  };

  outputs =
    {
      clash-compiler,
      clash-shockwaves,
      surfer,
      doctest-src,
      nixpkgs,
      self,
      systems,
      ...
    }:
    let
      systems = [
        "aarch64-darwin"
        "aarch64-linux"
        "x86_64-linux"
      ];

      forAllSystems = nixpkgs.lib.genAttrs (import systems);

      mdbookClashOverlay =
        final: _prev:
        let
          pkgs = pkgsFor final.stdenv.hostPlatform.system;

          clashGhcVersion = clash-compiler.ghcVersion.${final.stdenv.hostPlatform.system};
          clashPackages = final."clashPackages-${clashGhcVersion}";
          clash = pkgs.stdenv.mkDerivation {
            name = "clash-wrapped";

            buildCommand = ''
              mkdir -p $out/bin

              echo '#!${pkgs.bash}/bin/bash' > $out/bin/clash
              echo '${clashPackages.clash-ghc}/bin/clash -package-db ${ghcWithDoctest}/lib/*/lib/package.conf.d -package clash-shockwaves $@' >> $out/bin/clash
              chmod +x $out/bin/clash

              echo '#!${pkgs.bash}/bin/bash' > $out/bin/clashi
              echo '${clashPackages.clash-ghc}/bin/clashi -package-db ${ghcWithDoctest}/lib/*/lib/package.conf.d -package clash-shockwaves $@' >> $out/bin/clashi
              chmod +x $out/bin/clashi
            '';
          };
          # clash = clashPackages.clash-ghc.ove;
          shockwaves =
            clash-shockwaves.packages.${final.stdenv.hostPlatform.system}.${clashGhcVersion}.clash-shockwaves;
          doctest = final.haskell.lib.dontCheck (clashPackages.callCabal2nix "doctest" doctest-src { });
          ghcWithDoctest = clashPackages.ghcWithPackages (_: [
            doctest
            shockwaves
          ]);
          mdbook-clash-doctest = clashPackages.callCabal2nix "mdbook-clash-doctest" ./doctest-driver {
            inherit doctest;
          };
          runtimeDependencies = [
            clash
            mdbook-clash-doctest
            final.netlistsvg
            final.yosys
          ];

          mdbook-clash = final.rustPlatform.buildRustPackage {
            pname = "mdbook-clash";
            version = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).package.version;
            src = self;

            cargoLock.lockFile = ./Cargo.lock;

            nativeBuildInputs = [ final.makeWrapper ];
            postInstall = ''
              ln -s ${mdbook-clash-doctest}/bin/mdbook-clash-doctest \
                $out/bin/mdbook-clash-doctest
              wrapProgram $out/bin/mdbook-clash \
                --prefix PATH : ${final.lib.makeBinPath runtimeDependencies}
            '';

            passthru = {
              inherit
                clash
                doctest
                ghcWithDoctest
                mdbook-clash-doctest
                runtimeDependencies
                ;
            };

            meta = {
              description = "An mdBook preprocessor for checked Clash examples";
              license = final.lib.licenses.bsd2;
              mainProgram = "mdbook-clash";
            };
          };
        in
        {
          inherit mdbook-clash mdbook-clash-doctest;
        };

      overlay = nixpkgs.lib.composeManyExtensions [
        clash-compiler.overlays.default
        mdbookClashOverlay
      ];

      pkgsFor =
        system:
        import nixpkgs {
          inherit system;
          overlays = [ overlay ];
        };
    in
    {
      overlays.default = overlay;

      packages = forAllSystems (
        system:
        let
          pkgs = pkgsFor system;
        in
        clash-shockwaves.packages.${system}
        // {
          default = pkgs.mdbook-clash;
          inherit (pkgs) mdbook-clash mdbook-clash-doctest;
        }
      );

      apps = forAllSystems (system: {
        default = {
          type = "app";
          program = "${self.packages.${system}.default}/bin/mdbook-clash";
          meta.description = "Run the mdbook-clash preprocessor";
        };
      });

      checks = forAllSystems (system: {
        default = self.packages.${system}.mdbook-clash;
      });

      devShells = forAllSystems (
        system:
        let
          pkgs = pkgsFor system;
          inherit (pkgs.mdbook-clash) clash ghcWithDoctest;
        in
        {
          default = pkgs.mkShell {
            packages = [
              pkgs.cargo
              pkgs.cabal-install
              pkgs.clippy
              pkgs.mdbook
              pkgs.netlistsvg
              pkgs.rustc
              pkgs.rustfmt
              pkgs.yosys
              clash
              ghcWithDoctest
              surfer.packages.${system}.default
            ];

            shellHook = ''
              export PATH="${ghcWithDoctest}/bin:$PWD/scripts:$PWD/.dev-bin:$PATH"
              echo "mdbook-clash development shell (Clash toolchain)"
              echo "Build: cargo build"
              echo "Build doctest driver: build-doctest"
              echo "Example: mdbook build example"
              echo ""

              echo "Installed Surfer translator in $PWD/.surfer/translators"
              echo "Copy this installation folder ('.surfer/translators') to the root of your mdbook to properly install clash-shockwaves"
              mkdir -p .surfer
              ln -s ${clash-shockwaves.packages.${system}.surfer-shockwaves}/lib .surfer/translators
              ln -s .surfer example-shockwaves/.surfer
              echo ""
            '';
          };
        }
      );

      formatter = forAllSystems (system: (pkgsFor system).nixfmt);
    };
}
