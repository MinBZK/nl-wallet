packer {
  required_plugins {
    tart = {
      version = ">= 1.2.0"
      source  = "github.com/cirruslabs/tart"
    }
  }
}

variable "vm_base_name" {
  type = string
  # macos-golden-gate-xcode:27.3
  default = "ghcr.io/cirruslabs/macos-golden-gate-xcode@sha256:94b7a957fc748b3e0a8c70a13f51bd81500cd7114b08669525b50446275fc896"
}

variable "vm_name" {
  type = string
  default = "golden-gate-wallet:0.5.0"
}

source "tart-cli" "tart" {
  vm_base_name = "${var.vm_base_name}"
  vm_name      = "${var.vm_name}"
  cpu_count    = 4
  memory_gb    = 8
  disk_size_gb = 140
  headless     = true
  ssh_password = "admin"
  ssh_username = "admin"
  ssh_timeout  = "120s"
}

build {
  sources = ["source.tart-cli.tart"]

  provisioner "file" {
    source = pathexpand("~/.ssh/id_tart.pub")
    destination = "/Users/admin/.ssh/authorized_keys"
  }

  provisioner "shell" {
    # Switch to same Ruby as CI image
    inline = [
      "source ~/.zprofile",
      "rbenv version | grep -v system | xargs -n1 rbenv uninstall -f",
      "brew update",
      "brew upgrade ruby-build",
      "rbenv install 3.3.14",
      "rbenv global 3.3.14",
    ]
  }

  provisioner "shell" {
    # Switch to same Flutter as CI image
    inline = [
      "source ~/.zprofile",
      "set -eux",
      "git -C $FLUTTER_HOME fetch origin",
      "git -C $FLUTTER_HOME switch --detach 3.50.3",
      "dart --disable-analytics",
      "flutter config --no-analytics",
      "yes | sdkmanager --licenses",
      "flutter doctor --android-licenses",
      "flutter precache --ios",
      "dart pub global activate junitreport 2.0.2",
      "echo 'export PATH=\"$HOME/.pub-cache/bin:$PATH\"' >> ~/.zprofile",
    ]
  }

  provisioner "shell" {
    inline = [
      "source ~/.zprofile",
      "set -eux",
      "brew install rustup",
      "echo 'export PATH=\"$(brew --prefix rustup)/bin:$PATH\"' >> ~/.zprofile",
    ]
  }

  provisioner "shell" {
    inline = [
      "source ~/.zprofile",
      "set -eux",
      "rustup toolchain install 1.100.0 --profile minimal --component clippy",
      "rustup default 1.100.0",
      "cargo install cargo-expand --version 1.0.127",
      "cargo install lcov2xml --version 1.0.10",
      "rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios",
    ]
  }

  provisioner "shell" {
    inline = [
      "source ~/.zprofile",
      "set -eux",
      "brew install kubernetes-cli",
    ]
  }

  provisioner "shell" {
    inline = [
      "source ~/.zprofile",
      "set -eux",
      "brew install minio-mc",
    ]
  }

  provisioner "shell" {
    inline = [
      "source ~/.zprofile",
      "set -eux",
      "brew doctor || true", # brew doctor warns about formulae in taps with same name
      "flutter doctor",
    ]
  }
}
