use anyhow::{Context, Result};
use snowflake_api::SnowflakeApi;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use serde::{Deserialize, Serialize};
use colored::*;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct DataConnector {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub connector_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub database: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    pub credentials: SnowflakeCredentials,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct SnowflakeCredentials {
    pub account: String,
    pub username: String,
    pub password: String,
    pub warehouse: Option<String>,
    pub role: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct DataConnectorFile {
    #[serde(default)]
    data_connectors: Vec<DataConnector>,
    #[serde(skip_serializing_if = "Option::is_none")]
    default_connection: Option<String>,
}

pub struct Config {
    pub username: String,
    pub password: String,
    pub account: String,
    pub warehouse: Option<String>,
    pub database: Option<String>,
    pub schema: Option<String>,
    pub role: Option<String>,
    pub connection_id: Option<String>,
}

impl Config {
    pub fn get_config_path() -> PathBuf {
        dirs::home_dir()
            .expect("Could not find home directory")
            .join(".tensorstax")
            .join("data_connectors.yaml")
    }

    pub fn load_connections() -> Result<Vec<DataConnector>> {
        let config_path = Self::get_config_path();
        
        if !config_path.exists() {
            return Ok(Vec::new());
        }
        
        let contents = fs::read_to_string(&config_path)
            .context(format!("Failed to read config file at {:?}", config_path))?;
        
        let config: DataConnectorFile = serde_yaml::from_str(&contents)
            .context("Failed to parse YAML config file")?;
        
        Ok(config.data_connectors.into_iter()
            .filter(|c| c.connector_type == "snowflake")
            .collect())
    }

    pub fn get_default_connection() -> Result<Option<String>> {
        let config_path = Self::get_config_path();
        
        if !config_path.exists() {
            return Ok(None);
        }
        
        let contents = fs::read_to_string(&config_path)
            .context(format!("Failed to read config file at {:?}", config_path))?;
        
        let config: DataConnectorFile = serde_yaml::from_str(&contents)
            .context("Failed to parse YAML config file")?;
        
        Ok(config.default_connection)
    }

    pub fn save_connection(connector: &DataConnector) -> Result<()> {
        let config_path = Self::get_config_path();
        
        // Ensure directory exists
        if let Some(parent) = config_path.parent() {
            fs::create_dir_all(parent)?;
        }
        
        let mut connectors = Self::load_connections().unwrap_or_default();
        let default_connection = Self::get_default_connection().unwrap_or_default();
        
        // Remove existing connector with same ID if exists
        connectors.retain(|c| c.id != connector.id);
        
        // Add new connector
        connectors.push(connector.clone());
        
        let config = DataConnectorFile {
            data_connectors: connectors,
            default_connection,
        };
        
        let yaml = serde_yaml::to_string(&config)?;
        fs::write(&config_path, yaml)?;
        
        Ok(())
    }

    pub fn set_default_connection(connection_id: &str) -> Result<()> {
        let config_path = Self::get_config_path();
        
        let connectors = Self::load_connections()?;
        
        // Verify the connection exists
        if !connectors.iter().any(|c| c.id == connection_id) {
            return Err(anyhow::anyhow!("Connection '{}' not found", connection_id));
        }
        
        let config = DataConnectorFile {
            data_connectors: connectors,
            default_connection: Some(connection_id.to_string()),
        };
        
        let yaml = serde_yaml::to_string(&config)?;
        fs::write(&config_path, yaml)?;
        
        Ok(())
    }

    pub fn from_yaml(connection_id: Option<String>) -> Result<Self> {
        let connectors = Self::load_connections()?;
        
        if connectors.is_empty() {
            return Err(anyhow::anyhow!(
                "No Snowflake connections found in ~/.tensorstax/data_connectors.yaml\n\
                Run 'snowflake configure' to set up a connection"
            ));
        }
        
        let connector = if let Some(id) = &connection_id {
            connectors.iter()
                .find(|c| c.id == *id)
                .ok_or_else(|| anyhow::anyhow!("Connection '{}' not found", id))?
        } else if let Ok(Some(default_id)) = Self::get_default_connection() {
            // Use default connection if set
            connectors.iter()
                .find(|c| c.id == default_id)
                .ok_or_else(|| anyhow::anyhow!("Default connection '{}' not found", default_id))?
        } else {
            // Use first available connection
            &connectors[0]
        };
        
        Ok(Config {
            username: connector.credentials.username.clone(),
            password: connector.credentials.password.clone(),
            account: connector.credentials.account.clone(),
            warehouse: connector.credentials.warehouse.clone(),
            database: connector.database.clone(),
            schema: connector.schema.clone(),
            role: connector.credentials.role.clone(),
            connection_id: Some(connector.id.clone()),
        })
    }

    pub fn from_env() -> Result<Self> {
        dotenv::dotenv().ok();

        let username = env::var("SNOWFLAKE_USERNAME")
            .or_else(|_| env::var("SNOWFLAKE_USER"))
            .context("SNOWFLAKE_USERNAME or SNOWFLAKE_USER environment variable not set")?;
        
        let password = env::var("SNOWFLAKE_PASSWORD")
            .context("SNOWFLAKE_PASSWORD environment variable not set")?;
        
        let account = env::var("SNOWFLAKE_ACCOUNT")
            .context("SNOWFLAKE_ACCOUNT environment variable not set")?;
        
        let warehouse = env::var("SNOWFLAKE_WAREHOUSE").ok();
        let database = env::var("SNOWFLAKE_DATABASE").ok();
        let schema = env::var("SNOWFLAKE_SCHEMA").ok();
        let role = env::var("SNOWFLAKE_ROLE").ok();

        Ok(Config {
            username,
            password,
            account,
            warehouse,
            database,
            schema,
            role,
            connection_id: None,
        })
    }

    pub fn load() -> Result<Self> {
        // Try YAML first, fall back to env vars
        match Self::from_yaml(None) {
            Ok(config) => Ok(config),
            Err(_) => Self::from_env(),
        }
    }

    pub fn build_client(&self) -> Result<SnowflakeApi> {
        // Only pass schema if database is also specified
        // Snowflake requires a database context for schema to be valid
        let schema_to_use = if self.database.is_some() {
            self.schema.as_deref()
        } else {
            None
        };
        
        let api = SnowflakeApi::with_password_auth(
            &self.account,
            self.warehouse.as_deref(),
            self.database.as_deref(),
            schema_to_use,
            &self.username,
            self.role.as_deref(),
            &self.password,
        )?;

        Ok(api)
    }

    pub fn list_connections() -> Result<()> {
        let connectors = Self::load_connections()?;
        
        if connectors.is_empty() {
            println!("{}", "No Snowflake connections configured".dimmed());
            println!("Run 'snowflake configure' to add a connection");
            return Ok(());
        }
        
        let default_id = Self::get_default_connection().unwrap_or_default();
        
        println!("{}", "Configured Snowflake Connections".bright_blue().bold());
        for connector in connectors {
            let is_default = Some(&connector.id) == default_id.as_ref();
            let marker = if is_default { 
                format!("{} {}", "•".bright_cyan(), "(default)".bright_yellow()) 
            } else { 
                "•".bright_cyan().to_string() 
            };
            
            println!("\n  {} {}", marker, connector.id.bright_green());
            println!("    Name: {}", connector.name.white());
            println!("    Account: {}", connector.credentials.account.yellow());
            if let Some(ref db) = connector.database {
                println!("    Database: {}", db.cyan());
            }
            if let Some(ref sch) = connector.schema {
                println!("    Schema: {}", sch.cyan());
            }
            println!("    Username: {}", connector.credentials.username.white());
            
            if let Some(ref warehouse) = connector.credentials.warehouse {
                println!("    Warehouse: {}", warehouse.magenta());
            }
            if let Some(ref role) = connector.credentials.role {
                println!("    Role: {}", role.magenta());
            }
        }
        
        Ok(())
    }
}