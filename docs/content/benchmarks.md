---
title: Benchmarks
section: Performance
order: 6
description: Head-to-head benchmarks on Apple M2 (16 GiB RAM, Angular 21.2.26) comparing ngrs against the official TypeScript toolchain.
---

# Benchmarks

All measurements were recorded on **Apple M2 (8 cores, 16 GiB RAM)** using **Angular `21.2.26`**, `strict: true`, and `strictTemplates: true` across identical projects.

## Enterprise Production Build & Dev-Server

| Enterprise Workload | `@ngrs/build` | `@angular/build` | Speedup | Peak RSS Reduction |
| :--- | ---: | ---: | ---: | ---: |
| **NgModule Prod Build (620 cmps)** | **0.46s** | 9.42s | **20.63x** | 563 MiB vs 2,023 MiB (**3.59x lower**) |
| **Standalone Prod Build (2,000 cmps)** | **0.86s** | 16.97s | **19.78x** | 1,046 MiB vs 1,736 MiB (**1.66x lower**) |
| **Angular Material Prod Build (600 cmps)** | **1.13s** | 15.46s | **13.72x** | 915 MiB vs 2,690 MiB (**2.94x lower**) |
| **Dev-Server Ready (2,000 cmps)** | **1.63s–1.87s** | 19.89s | **10.6x–12.2x** | 1,815 MiB vs 2,649 MiB (**1.46x lower**) |
| **Component HMR (`.html` edit)** | **31ms – 180ms** | 6.65s – 13.55s | **75x – 347x** | Flat steady RSS |

## Core Compiler & Linker Microbenchmarks

| Microbenchmark Workload | `ngrs` (Rust) | Official TS | Speedup | Peak RSS |
| :--- | ---: | ---: | ---: | ---: |
| **AOT + Strict TCB (25 cmps)** | **43.08 ms** | 1,125.99 ms | **26.14x** | 66.6 MiB vs 427.2 MiB |
| **AOT + Strict TCB (150 cmps)** | **89.19 ms** | 2,503.64 ms | **28.07x** | 110.9 MiB vs 590.5 MiB |
| **AOT + Strict TCB (500 cmps)** | **215.38 ms** | 6,077.68 ms | **28.22x** | 208.3 MiB vs 888.1 MiB |
| **AOT + Strict TCB (1,000 cmps)** | **410.11 ms** | 10,974.52 ms | **26.76x** | 332.1 MiB vs 1,436.3 MiB |
| **Partial-Ivy Linker (40 FESM2022)** | **10.19 ms** | 318.27 ms | **31.23x** | 127.3 MiB vs 399.1 MiB |
| **Incremental `.html` Rebuild (150 cmps)** | **2.04 ms** | 442.64 ms | **216.98x** | 193.4 MiB vs 650.3 MiB |
