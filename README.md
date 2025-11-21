# Snowflake CLI Tool (Rust)

A command-line interface for interacting with Snowflake databases, written in Rust.

## Features

- Execute SQL queries
- List databases
- List schemas
- List tables
- List columns with types
- List warehouses
- JSON output support
- Environment variable configuration

## Installation

```bash
cargo build --release
```

## Configuration

Set the following environment variables or create a `.env` file:

```bash
# Required (can use SNOWFLAKE_USER or SNOWFLAKE_USERNAME)
SNOWFLAKE_USERNAME=your_username
SNOWFLAKE_PASSWORD=your_password
SNOWFLAKE_ACCOUNT=your_account

# Optional
SNOWFLAKE_WAREHOUSE=your_warehouse
SNOWFLAKE_DATABASE=your_database
SNOWFLAKE_SCHEMA=your_schema
SNOWFLAKE_ROLE=your_role
```

## Usage

### Execute a query
```bash
snowflake-cli query "SELECT * FROM my_table LIMIT 10"
```

### List databases
```bash
snowflake-cli list-databases
```

### List schemas
```bash
snowflake-cli list-schemas
snowflake-cli list-schemas --database MY_DATABASE
```

### List tables
```bash
snowflake-cli list-tables
snowflake-cli list-tables --database MY_DATABASE --schema MY_SCHEMA
```

### List columns with types
```bash
snowflake-cli list-columns MY_TABLE
snowflake-cli list-columns MY_TABLE --database MY_DATABASE --schema MY_SCHEMA
```

### List warehouses
```bash
snowflake-cli list-warehouses
```

### JSON output
Add `--json` flag to any command for JSON output:
```bash
snowflake-cli --json list-databases
snowflake-cli --json query "SELECT * FROM my_table"
```

## Examples

```bash
# Set up environment
export SNOWFLAKE_USERNAME=myuser
export SNOWFLAKE_PASSWORD=mypassword
export SNOWFLAKE_ACCOUNT=myaccount.us-east-1

# Run queries
./target/release/snowflake-cli query "SHOW DATABASES"
./target/release/snowflake-cli list-tables --database MYDB --schema PUBLIC
./target/release/snowflake-cli list-columns users --database MYDB --schema PUBLIC
```