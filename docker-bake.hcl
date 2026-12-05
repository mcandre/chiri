variable "VERSION" {
    default = "test"
}

variable "PLATFORMS" {
    # Skip slow ISA's from Apple Silicon hosts
    # Drop 32-bit support
    # Work around buildx quirks
    default = [
        # "linux/386",
        # "linux/amd64",
        # "linux/arm/v6",
        # "linux/arm/v7",
        "linux/arm64/v8",
        # "linux/ppc64le",
        # "linux/riscv64",
        # "linux/s390x",
    ]
}

variable "PRODUCTION" {
    default = [
        "chiri",
    ]
}

variable "TEST" {
    default = [
        "test",
    ]
}

group "production" {
    targets = PRODUCTION
}

group "test" {
    targets = TEST
}

group "all" {
    targets = concat(PRODUCTION, TEST)
}

target "chiri" {
    platforms = PLATFORMS
    tags = [
        "n4jm4/chiri:${VERSION}",
        "n4jm4/chiri",
    ]
}

target "test" {
    platforms = PLATFORMS
    tags = [
        "n4jm4/chiri:test",
    ]
}
