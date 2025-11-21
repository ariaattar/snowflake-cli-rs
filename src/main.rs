mod config;
mod commands;

use anyhow::Result;
use clap::{Parser, Subcommand};
use config::{Config, DataConnector, SnowflakeCredentials};
use colored::*;
use std::io::{self, Write};

#[derive(Parser)]
#[command(name = "snowflake")]
#[command(about = "Snowflake CLI - Execute queries and explore your data warehouse", long_about = None)]
struct Cli {
    /// Connection ID to use (from ~/.tensorstax/data_connectors.yaml)
    #[arg(short = 'c', long, global = true)]
    connection: Option<String>,
    
    /// Use environment variables instead of YAML config
    #[arg(long, global = true)]
    use_env: bool,
    
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Configure a new Snowflake connection
    Configure {
        /// Connection ID (e.g., my-snowflake-db)
        #[arg(short, long)]
        id: Option<String>,
        
        /// List all configured connections
        #[arg(short, long)]
        list: bool,
        
        /// Set a connection as default
        #[arg(short = 'd', long)]
        set_default: Option<String>,
    },
    
    /// Execute a SQL query
    Query {
        /// SQL query to execute
        query: String,
        
        /// Output format: table or json
        #[arg(short = 'f', long, default_value = "table")]
        format: String,
    },
    
    /// List databases in your Snowflake account
    Databases {
        /// Output format: table or json
        #[arg(short = 'f', long, default_value = "table")]
        format: String,
    },
    
    /// List schemas
    Schemas {
        /// Filter by database
        #[arg(short = 'd', long)]
        database: Option<String>,
        
        /// Output format: table or json
        #[arg(short = 'f', long, default_value = "table")]
        format: String,
    },
    
    /// List tables
    Tables {
        /// Filter by database
        #[arg(short = 'd', long)]
        database: Option<String>,
        
        /// Filter by schema
        #[arg(short = 's', long)]
        schema: Option<String>,
        
        /// Output format: table or json
        #[arg(short = 'f', long, default_value = "table")]
        format: String,
    },
    
    /// Show columns for a table
    Columns {
        /// Table name
        table: String,
        
        /// Database name
        #[arg(short = 'd', long)]
        database: Option<String>,
        
        /// Schema name
        #[arg(short = 's', long)]
        schema: Option<String>,
        
        /// Output format: table or json
        #[arg(short = 'f', long, default_value = "table")]
        format: String,
    },
    
    /// List warehouses
    Warehouses {
        /// Output format: table or json
        #[arg(short = 'f', long, default_value = "table")]
        format: String,
    },
    
    /// Show current connection info
    Info,
    
    /// Export query results to CSV
    Export {
        /// SQL query or table name to export
        source: String,
        
        /// Output file path
        #[arg(short = 'o', long)]
        output: String,
        
        /// Use SELECT * FROM <source> if source is a table name
        #[arg(short = 't', long)]
        table: bool,
        
        /// Include header row
        #[arg(long, default_value = "true")]
        header: bool,
    },
    
    /// Import CSV file into Snowflake table
    Import {
        /// Path to CSV file
        file: String,
        
        /// Target table name (database.schema.table)
        #[arg(short = 't', long)]
        table: String,
        
        /// Create table if it doesn't exist
        #[arg(long)]
        create: bool,
        
        /// Truncate table before loading
        #[arg(long)]
        truncate: bool,
        
        /// Skip header row
        #[arg(long, default_value = "true")]
        skip_header: bool,
    },
}

fn prompt(message: &str) -> String {
    print!("{}: ", message);
    io::stdout().flush().unwrap();
    let mut input = String::new();
    io::stdin().read_line(&mut input).unwrap();
    input.trim().to_string()
}

fn prompt_password(message: &str) -> String {
    print!("{}: ", message);
    io::stdout().flush().unwrap();
    
    // Note: In production, you'd want to use a proper password input library
    // that hides the input. For now, we'll just use regular input with a warning
    println!("{}", "(Note: Password will be visible)".dimmed());
    
    let mut input = String::new();
    io::stdin().read_line(&mut input).unwrap();
    input.trim().to_string()
}

fn configure_connection(id: Option<String>) -> Result<()> {
    println!("{}", "Configure Snowflake Connection".bright_blue().bold());
    println!();
    
    let connection_id = id.unwrap_or_else(|| prompt("Connection ID (e.g., my-snowflake-db)"));
    let name = prompt("Connection Name (e.g., My Production Database)");
    let account = prompt("Account (e.g., xy12345.us-east-1)");
    let username = prompt("Username");
    let password = prompt_password("Password");
    
    let database = {
        let input = prompt("Database (optional - press Enter to skip)");
        if input.is_empty() { None } else { Some(input) }
    };
    
    let schema = {
        let input = prompt("Schema (optional - press Enter to skip)");
        if input.is_empty() { None } else { Some(input) }
    };
    
    let warehouse = {
        let input = prompt("Warehouse (optional - press Enter to skip)");
        if input.is_empty() { None } else { Some(input) }
    };
    
    let role = {
        let input = prompt("Role (optional - press Enter to skip)");
        if input.is_empty() { None } else { Some(input) }
    };
    
    let connector = DataConnector {
        id: connection_id.clone(),
        name: name.clone(),
        connector_type: "snowflake".to_string(),
        database,
        schema,
        credentials: SnowflakeCredentials {
            account,
            username,
            password,
            warehouse,
            role,
        },
    };
    
    Config::save_connection(&connector)?;
    
    // Ask if this should be the default connection
    let set_as_default = {
        let input = prompt("Set as default connection? (y/N)");
        input.to_lowercase() == "y" || input.to_lowercase() == "yes"
    };
    
    if set_as_default {
        Config::set_default_connection(&connection_id)?;
    }
    
    println!();
    println!("{} Connection '{}' saved successfully!", "✓".green().bold(), connection_id.bright_green());
    if set_as_default {
        println!("{} Set as default connection", "✓".green().bold());
    }
    println!("Configuration saved to: {}", Config::get_config_path().display());
    
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    
    // Handle configure command separately (doesn't need connection)
    if let Commands::Configure { id, list, set_default } = cli.command {
        if list {
            Config::list_connections()?;
        } else if let Some(default_id) = set_default {
            Config::set_default_connection(&default_id)?;
            println!("{} Connection '{}' set as default!", "✓".green().bold(), default_id.bright_green());
            println!("\n{}", "To see all connections, run: snowflake configure --list".dimmed());
        } else {
            configure_connection(id)?;
        }
        return Ok(());
    }
    
    // Load configuration
    let config = if cli.use_env {
        Config::from_env()?
    } else if let Some(connection_id) = cli.connection {
        Config::from_yaml(Some(connection_id))?
    } else {
        Config::load()?
    };
    
    // Show connection info
    println!("{}", "Snowflake CLI".bright_blue().bold());
    if let Some(ref connection_id) = config.connection_id {
        println!("  Connection: {}", connection_id.bright_green());
    }
    println!("  Account: {}", config.account.bright_white());
    if let Some(ref warehouse) = config.warehouse {
        println!("  Warehouse: {}", warehouse.cyan());
    }
    if let Some(ref database) = config.database {
        println!("  Database: {}", database.green());
        // Only show schema if database is specified
        if let Some(ref schema) = config.schema {
            println!("  Schema: {}", schema.yellow());
        }
    }
    if let Some(ref role) = config.role {
        println!("  Role: {}", role.magenta());
    }
    println!();
    
    // Build the client
    let mut client = config.build_client()?;
    
    match cli.command {
        Commands::Query { query, format } => {
            let is_json = format == "json";
            commands::execute_query(&mut client, &query, is_json).await?;
        }
        
        Commands::Databases { format } => {
            let is_json = format == "json";
            if !is_json {
                println!("{}", "Fetching databases...".dimmed());
            }
            commands::list_databases(&mut client, is_json).await?;
        }
        
        Commands::Schemas { database, format } => {
            let is_json = format == "json";
            if !is_json {
                let db_info = database.as_ref()
                    .map(|d| format!(" in database '{}'", d))
                    .unwrap_or_default();
                println!("{}{}", "Fetching schemas".dimmed(), db_info.dimmed());
            }
            commands::list_schemas(&mut client, database.as_deref(), is_json).await?;
        }
        
        Commands::Tables { database, schema, format } => {
            let is_json = format == "json";
            if !is_json {
                let filter_info = match (database.as_ref(), schema.as_ref()) {
                    (Some(d), Some(s)) => format!(" in {}.{}", d, s),
                    (Some(d), None) => format!(" in database {}", d),
                    (None, Some(s)) => format!(" in schema {}", s),
                    _ => String::new(),
                };
                println!("{}{}", "Fetching tables".dimmed(), filter_info.dimmed());
            }
            commands::list_tables(&mut client, database.as_deref(), schema.as_deref(), is_json).await?;
        }
        
        Commands::Columns { table, database, schema, format } => {
            let is_json = format == "json";
            if !is_json {
                let table_ref = if let Some(d) = database.as_ref() {
                    if let Some(s) = schema.as_ref() {
                        format!("{}.{}.{}", d, s, table)
                    } else {
                        format!("{}.{}", d, table)
                    }
                } else if let Some(s) = schema.as_ref() {
                    format!("{}.{}", s, table)
                } else {
                    table.clone()
                };
                println!("{} {}", "Fetching columns for".dimmed(), table_ref.bright_green());
            }
            commands::list_columns(&mut client, &table, database.as_deref(), schema.as_deref(), is_json).await?;
        }
        
        Commands::Warehouses { format } => {
            let is_json = format == "json";
            if !is_json {
                println!("{}", "Fetching warehouses...".dimmed());
            }
            commands::list_warehouses(&mut client, is_json).await?;
        }
        
        Commands::Export { source, output, table, header } => {
            commands::export_to_csv(&mut client, &source, &output, table, header).await?;
        }
        
        Commands::Import { file, table, create, truncate, skip_header } => {
            commands::import_from_csv(&mut client, &file, &table, create, truncate, skip_header).await?;
        }
        
        Commands::Info => {
            println!("\n{}", "Connection Configuration".bright_blue().bold());
            
            if let Some(connection_id) = config.connection_id {
                println!("  Source: {}", format!("~/.tensorstax/data_connectors.yaml ({})", connection_id).bright_green());
            } else {
                println!("  Source: {}", "Environment Variables".yellow());
            }
            
            println!("  Username: {}", config.username.bright_white());
            println!("  Account: {}", config.account.bright_white());
            
            if let Some(warehouse) = config.warehouse {
                println!("  Warehouse: {}", warehouse.cyan());
            } else {
                println!("  Warehouse: {}", "not set".dimmed());
            }
            
            if let Some(database) = config.database {
                println!("  Database: {}", database.green());
            } else {
                println!("  Database: {}", "not set".dimmed());
            }
            
            if let Some(schema) = config.schema {
                println!("  Schema: {}", schema.yellow());
            } else {
                println!("  Schema: {}", "not set".dimmed());
            }
            
            if let Some(role) = config.role {
                println!("  Role: {}", role.magenta());
            } else {
                println!("  Role: {}", "not set".dimmed());
            }
            
            println!("\n{}", "Configuration Locations".dimmed());
            println!("  • Config file: {}", Config::get_config_path().display());
            println!("  • Environment variables:");
            println!("    - SNOWFLAKE_USER or SNOWFLAKE_USERNAME");
            println!("    - SNOWFLAKE_PASSWORD");
            println!("    - SNOWFLAKE_ACCOUNT");
            println!("    - SNOWFLAKE_WAREHOUSE (optional)");
            println!("    - SNOWFLAKE_DATABASE (optional)");
            println!("    - SNOWFLAKE_SCHEMA (optional)");
            println!("    - SNOWFLAKE_ROLE (optional)");
            
            println!("\n{}", "Usage Tips".dimmed());
            println!("  • Use 'snowflake configure' to add a connection");
            println!("  • Use 'snowflake configure --list' to see all connections");
            println!("  • Use '--connection <id>' to select a specific connection");
            println!("  • Use '--use-env' to force environment variables");
        }
        
        Commands::Configure { .. } => {
            // Already handled above
            unreachable!()
        }
    }
    
    Ok(())
}