use clap::{Parser, Subcommand};

/// ngrs — Angular Compiler in Rust
#[derive(Parser)]
#[command(name = "ngrs", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Compile an Angular project
    Compile {
        /// Path to tsconfig.json or project root
        #[arg(default_value = ".")]
        project: String,
    },
    /// Watch mode
    Watch {
        #[arg(default_value = ".")]
        project: String,
    },
    /// Extract i18n messages
    #[command(name = "xi18n")]
    ExtractI18n {
        #[arg(default_value = ".")]
        project: String,
    },
}

fn main() {
    let cli = Cli::parse();
    match cli.command {
        Commands::Compile { project } => {
            println!("ngrs: compiling {project}");
        }
        Commands::Watch { project } => {
            println!("ngrs: watching {project}");
        }
        Commands::ExtractI18n { project } => {
            println!("ngrs: extracting i18n from {project}");
        }
    }
}
