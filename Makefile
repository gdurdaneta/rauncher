# Rauncher - siempre compila en release
.PHONY: build run clean

build:
	cargo build --release

run: build
	./target/release/rauncher

clean:
	cargo clean

# Por defecto: compilar release
all: build
