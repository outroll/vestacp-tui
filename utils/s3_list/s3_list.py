#!/usr/bin/env python3
"""List files and sizes from an S3-compatible API."""

import argparse
import boto3
from botocore.config import Config


def human_size(size_bytes: int) -> str:
    """Convert bytes to human-readable format."""
    for unit in ("B", "KB", "MB", "GB", "TB"):
        if size_bytes < 1024:
            return f"{size_bytes:.1f} {unit}"
        size_bytes /= 1024
    return f"{size_bytes:.1f} PB"


def list_objects(
    endpoint: str,
    bucket: str,
    access_key: str,
    secret_key: str,
    prefix: str = "",
    region: str = "us-east-1",
) -> None:
    """List all objects in the bucket with their sizes."""
    s3 = boto3.client(
        "s3",
        endpoint_url=endpoint,
        aws_access_key_id=access_key,
        aws_secret_access_key=secret_key,
        region_name=region,
        config=Config(signature_version="s3v4"),
    )

    paginator = s3.get_paginator("list_objects_v2")
    total_size = 0
    total_count = 0

    for page in paginator.paginate(Bucket=bucket, Prefix=prefix):
        for obj in page.get("Contents", []):
            size = obj["Size"]
            total_size += size
            total_count += 1
            print(f"{human_size(size):>12}  {obj['Key']}")

    print(f"\n{total_count} objects, {human_size(total_size)} total")


def main() -> None:
    parser = argparse.ArgumentParser(description="List files in S3-compatible storage")
    parser.add_argument("--endpoint", "-e", required=True, help="S3 endpoint URL")
    parser.add_argument("--bucket", "-b", required=True, help="Bucket name")
    parser.add_argument("--access-key", "-a", required=True, help="Access key ID")
    parser.add_argument("--secret-key", "-s", required=True, help="Secret access key")
    parser.add_argument("--prefix", "-p", default="", help="Filter by key prefix")
    parser.add_argument("--region", "-r", default="us-east-1", help="Region name")

    args = parser.parse_args()

    list_objects(
        endpoint=args.endpoint,
        bucket=args.bucket,
        access_key=args.access_key,
        secret_key=args.secret_key,
        prefix=args.prefix,
        region=args.region,
    )


if __name__ == "__main__":
    main()
