use clap::{ArgAction, Parser, Subcommand};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "ngxtop",
    version,
    about = "Real-time metrics for nginx, Apache, and Caddy access logs"
)]
pub struct Cli {
    #[arg(short = 'l', long = "access-log", global = true)]
    pub access_log: Option<PathBuf>,

    #[arg(
        short = 'f',
        long = "log-format",
        default_value = "combined",
        global = true
    )]
    pub log_format: String,

    #[arg(long = "no-follow", global = true)]
    pub no_follow: bool,

    #[arg(short = 't', long = "interval", default_value_t = 2.0, global = true)]
    pub interval: f64,

    #[arg(
        short = 'g',
        long = "group-by",
        default_value = "request_path",
        global = true
    )]
    pub group_by: String,

    #[arg(short = 'w', long = "having", default_value = "1", global = true)]
    pub having: String,

    #[arg(short = 'o', long = "order-by", default_value = "count", global = true)]
    pub order_by: String,

    #[arg(short = 'n', long = "limit", default_value_t = 10, global = true)]
    pub limit: usize,

    #[arg(short = 'a', long = "a", action = ArgAction::Append, global = true)]
    pub aggregations: Vec<String>,

    #[arg(short = 'c', long = "config", global = true)]
    pub config: Option<PathBuf>,

    #[arg(short = 'i', long = "filter", global = true)]
    pub filter: Option<String>,

    #[arg(short = 'p', long = "pre-filter", global = true)]
    pub pre_filter: Option<String>,

    #[arg(short = 'v', long = "verbose", action = ArgAction::Count, global = true)]
    pub verbose: u8,

    #[arg(short = 'd', long = "debug", global = true)]
    pub debug: bool,

    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    Print {
        #[arg(required = true)]
        vars: Vec<String>,
    },
    Top {
        #[arg(required = true)]
        vars: Vec<String>,
    },
    Avg {
        #[arg(required = true)]
        vars: Vec<String>,
    },
    Sum {
        #[arg(required = true)]
        vars: Vec<String>,
    },
    Query {
        #[arg(required = true, trailing_var_arg = true)]
        query: Vec<String>,
    },
    Info,
}
